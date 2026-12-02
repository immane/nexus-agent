//! Server-local coordination of participating built-in mutations. Nothing
//! here claims to exclude independent editors, processes, or plugins.

use std::cell::Cell;
use std::collections::HashSet;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use nxa_core::{
    AgentError, EffectState, ErrorCategory, Evidence, ExecutionStatus, RetryGuidance, ToolCall,
    ToolContext, ToolOutcome, ToolPort, ToolRegistration, ToolSpec,
};
use nxa_permissions::{
    DirectoryPolicy, EditAuthority, EditEffect, EditOutcome, HELPER_PATCH_SCOPE, MAX_EDIT_FILES,
};

use crate::ScopedPatcher;
use crate::fs::read_patch_text;
use crate::fs_access::{EntryKey, FileStamp, is_replacement_stage, open_patch_source};

/// One instance per server, shared by all local development sessions.
#[derive(Clone, Default)]
pub struct MutationOwnership(Arc<Mutex<HashSet<EntryKey>>>);

impl MutationOwnership {
    fn claim(&self, keys: Vec<EntryKey>) -> Result<Claim, &'static str> {
        let mut owned = self.0.lock().expect("mutation ownership lock");
        if keys
            .iter()
            .any(|key| owned.iter().any(|active| key.conflicts_with(active)))
        {
            return Err("filesystem target already has an active mutation or Helper reservation");
        }
        owned.extend(keys.iter().cloned());
        Ok(Claim {
            table: self.clone(),
            keys,
        })
    }

    pub(crate) fn claim_mutation(&self, key: EntryKey) -> Result<Claim, &'static str> {
        if is_replacement_stage(&key.name) {
            return Err("filesystem target is reserved for host replacement staging");
        }
        if key.name.to_str().is_none() {
            return Err("mutation target spelling is not UTF-8");
        }
        self.claim(vec![key])
    }
}

pub(crate) struct Claim {
    table: MutationOwnership,
    keys: Vec<EntryKey>,
}

impl Claim {
    /// Used only by single-entry built-in mutations.
    pub(crate) fn name(&self) -> &str {
        self.keys[0]
            .name
            .to_str()
            .expect("mutation spelling was validated")
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut owned = self.table.0.lock().expect("mutation ownership lock");
        for key in &self.keys {
            owned.remove(key);
        }
    }
}

/// Project policy and descriptor pinned by the session before any task runs.
pub struct EditProject {
    policy: DirectoryPolicy,
    patcher: ScopedPatcher,
    ownership: MutationOwnership,
}

impl EditProject {
    pub fn bind(root: &Path, ownership: MutationOwnership) -> Result<Arc<Self>, AgentError> {
        let policy = DirectoryPolicy::new(root)
            .map_err(|message| edit_error(ErrorCategory::InvalidInput, message))?;
        let patcher = ScopedPatcher::with_root(policy.root())?;
        Ok(Arc::new(Self {
            policy,
            patcher,
            ownership,
        }))
    }

    pub fn root(&self) -> &Path {
        self.policy.root()
    }

    pub fn is_current(&self) -> bool {
        self.patcher.root_is_current()
    }

    pub fn prepare(
        self: &Arc<Self>,
        paths: &[&str],
        context: &ToolContext,
    ) -> Result<(ToolRegistration, Arc<dyn EditAuthority>), AgentError> {
        let (patch, lease) = prepare_patch(self, paths, context)?;
        Ok((ToolRegistration::mutation(Arc::new(patch)), lease))
    }
}

/// Prepares a patch port and a lease together. Preparation performs bounded
/// filesystem inspection; only the runtime activates the lease for a live job.
fn prepare_patch(
    project: &Arc<EditProject>,
    paths: &[&str],
    context: &ToolContext,
) -> Result<(ProjectPatch, Arc<Lease>), AgentError> {
    if paths.is_empty() || paths.len() > MAX_EDIT_FILES {
        return Err(edit_error(
            ErrorCategory::InvalidInput,
            "Edit requires one to eight files",
        ));
    }
    let EditProject {
        policy,
        patcher,
        ownership,
    } = project.as_ref();
    let mut rows = Vec::with_capacity(paths.len());
    let mut keys = HashSet::new();
    for &path in paths {
        context.check_active()?;
        let target = policy
            .helper_edit_path(path)
            .map_err(|message| edit_error(ErrorCategory::PermissionDenied, message))?;
        let opened = open_target(policy, patcher, &target).map_err(|_| {
            edit_error(
                ErrorCategory::InvalidInput,
                "edit target is not an existing safe regular file",
            )
        })?;
        if !keys.insert(opened.key.clone()) {
            return Err(edit_error(
                ErrorCategory::InvalidInput,
                "edit files include a duplicate or alias",
            ));
        }
        let text = read_patch_text(&opened.source, context)?;
        if text.contains('\0') || FileStamp::read(&opened.source).ok() != Some(opened.stamp) {
            return Err(edit_error(
                ErrorCategory::InvalidInput,
                "edit target is not stable text",
            ));
        }
        rows.push(Row {
            effect: EditEffect {
                path: path.into(),
                applied_patches: 0,
                last_outcome: EditOutcome::NotRun,
            },
            key: opened.key,
            expected: Some(opened.stamp),
            busy: false,
        });
    }
    let lease = Arc::new(Lease {
        project: policy.root().to_owned(),
        ownership: ownership.clone(),
        state: Mutex::new(LeaseState {
            rows,
            claim: None,
            deadline: None,
            revoked: false,
        }),
        #[cfg(test)]
        gate: Mutex::new(None),
    });
    let spec = ToolSpec::new(
        patcher.describe().id().clone(),
        "Replace one unique exact text occurrence. Use exactly an assigned project-relative path. Only existing assigned files can be patched.",
        crate::fs::PATCH_SCHEMA,
    )?;
    Ok((
        ProjectPatch {
            project: project.clone(),
            lease: lease.clone(),
            spec,
        },
        lease,
    ))
}

struct Row {
    effect: EditEffect,
    key: EntryKey,
    expected: Option<FileStamp>,
    busy: bool,
}

struct LeaseState {
    rows: Vec<Row>,
    claim: Option<Claim>,
    deadline: Option<Instant>,
    revoked: bool,
}

impl LeaseState {
    fn release_if_drained(&mut self) {
        if self.revoked && !self.rows.iter().any(|row| row.busy) {
            self.claim.take();
        }
    }
}

struct Lease {
    project: PathBuf,
    ownership: MutationOwnership,
    state: Mutex<LeaseState>,
    #[cfg(test)]
    gate: Mutex<Option<Arc<TestCommitGate>>>,
}

#[cfg(test)]
type TestCommitGate = dyn Fn(CommitStage) + Send + Sync;

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum CommitStage {
    Staged,
    Admitted,
}

impl EditAuthority for Lease {
    fn project(&self) -> &Path {
        &self.project
    }

    fn activate(&self, deadline: Instant) -> Result<(), &'static str> {
        let mut state = self.state.lock().expect("edit lease lock");
        if state.revoked || state.claim.is_some() || Instant::now() >= deadline {
            return Err("edit authority is not available");
        }
        state.claim = Some(
            self.ownership
                .claim(state.rows.iter().map(|row| row.key.clone()).collect())?,
        );
        state.deadline = Some(deadline);
        Ok(())
    }

    fn revoke(&self) {
        let mut state = self.state.lock().expect("edit lease lock");
        state.revoked = true;
        state.release_if_drained();
    }

    fn effects(&self) -> Vec<EditEffect> {
        self.state
            .lock()
            .expect("edit lease lock")
            .rows
            .iter()
            .map(|row| row.effect.clone())
            .collect()
    }
}

impl Lease {
    fn begin(&self, path: &str, context: &ToolContext) -> Option<EditAttempt<'_>> {
        let mut state = self.state.lock().expect("edit lease lock");
        if !state.can_write(context) {
            return None;
        }
        let index = state
            .rows
            .iter()
            .position(|row| row.effect.path == path && !row.busy)?;
        let row = &mut state.rows[index];
        row.busy = true;
        row.effect.last_outcome = EditOutcome::Unconfirmed;
        Some(EditAttempt {
            lease: self,
            index,
            key: row.key.clone(),
            expected: row.expected,
            staged: Cell::new(None),
        })
    }
}

impl LeaseState {
    fn can_write(&self, context: &ToolContext) -> bool {
        !self.revoked
            && self.claim.is_some()
            && self
                .deadline
                .is_some_and(|deadline| Instant::now() < deadline)
            && context.check_active().is_ok()
    }
}

pub(crate) struct EditAttempt<'a> {
    lease: &'a Lease,
    index: usize,
    key: EntryKey,
    expected: Option<FileStamp>,
    staged: Cell<Option<FileStamp>>,
}

impl EditAttempt<'_> {
    pub(crate) fn record_staged(&self, replacement: &File) -> io::Result<()> {
        self.staged
            .set(Some(FileStamp::read(replacement)?.validate_replaceable()?));
        Ok(())
    }

    /// Linearizes the decision to replace with `revoke`. No filesystem I/O
    /// runs under this lock; this worker retains its claim through rename.
    pub(crate) fn admit_commit(&self, context: &ToolContext) -> io::Result<()> {
        let state = self.lease.state.lock().expect("edit lease lock");
        if !state.can_write(context) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        drop(state);
        #[cfg(test)]
        self.test_gate(CommitStage::Admitted);
        Ok(())
    }

    #[cfg(test)]
    fn test_gate(&self, stage: CommitStage) {
        let gate = self.lease.gate.lock().unwrap().clone();
        if let Some(gate) = gate {
            gate(stage);
        }
    }

    pub(crate) fn applied(&self, file: &File) {
        let stamp = FileStamp::read(file)
            .and_then(FileStamp::validate_replaceable)
            .ok()
            .filter(|stamp| {
                self.staged
                    .get()
                    .is_some_and(|staged| stamp.matches_staged(staged))
            });
        let mut state = self.lease.state.lock().expect("edit lease lock");
        let row = &mut state.rows[self.index];
        row.expected = stamp;
        row.effect.applied_patches += 1;
        row.effect.last_outcome = EditOutcome::Applied;
    }

    fn failed(&self, outcome: EditOutcome) {
        self.lease.state.lock().expect("edit lease lock").rows[self.index]
            .effect
            .last_outcome = outcome;
    }
}

impl Drop for EditAttempt<'_> {
    fn drop(&mut self) {
        let mut state = self.lease.state.lock().expect("edit lease lock");
        state.rows[self.index].busy = false;
        state.release_if_drained();
    }
}

struct OpenTarget {
    parent: File,
    source: File,
    key: EntryKey,
    stamp: FileStamp,
}

fn open_target(
    policy: &DirectoryPolicy,
    patcher: &ScopedPatcher,
    path: &Path,
) -> io::Result<OpenTarget> {
    let (parent, actual_parent) =
        patcher.edit_parent(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let source = open_patch_source(
        &parent,
        path.file_name().ok_or(io::ErrorKind::InvalidInput)?,
    )?;
    let stamp = FileStamp::read(&source)?.validate_replaceable()?;
    let key = EntryKey::new(
        &parent,
        path.file_name().ok_or(io::ErrorKind::InvalidInput)?,
        Some(&source),
    )?;
    if key.name.to_str().is_none()
        || is_replacement_stage(&key.name)
        || !policy.permits_helper_edit(&actual_parent.join(&key.name))
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(OpenTarget {
        parent,
        source,
        key,
        stamp,
    })
}

struct ProjectPatch {
    project: Arc<EditProject>,
    lease: Arc<Lease>,
    spec: ToolSpec,
}

impl ToolPort for ProjectPatch {
    fn describe(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        let denied = || {
            edit_tool_outcome(
                ExecutionStatus::Denied,
                EffectState::NotStarted,
                "patch must target an active assigned file",
            )
        };
        if context.scope().as_str() != HELPER_PATCH_SCOPE || context.run() != Some(call.run()) {
            return denied();
        }
        let Ok(args) = serde_json::from_str::<serde_json::Value>(call.args().as_str()) else {
            return denied();
        };
        let (Some(path), Some(old), Some(new)) = (
            args["path"].as_str(),
            args["old_text"].as_str(),
            args["new_text"].as_str(),
        ) else {
            return denied();
        };
        let Some(attempt) = self.lease.begin(path, context) else {
            return denied();
        };
        let conflict = || {
            edit_error(
                ErrorCategory::InvalidInput,
                "assigned file changed since its last confirmed version",
            )
        };
        let result = (|| {
            let EditProject {
                policy, patcher, ..
            } = self.project.as_ref();
            let target = policy.helper_edit_path(path).map_err(|_| conflict())?;
            let opened = open_target(policy, patcher, &target).map_err(|_| conflict())?;
            if opened.key != attempt.key || Some(opened.stamp) != attempt.expected {
                return Err(conflict());
            }
            let name = opened.key.name.to_str().ok_or_else(conflict)?;
            patcher.apply_to_source(
                &opened.parent,
                name,
                &opened.source,
                opened.stamp,
                old,
                new,
                context,
                Some(&attempt),
                || {
                    #[cfg(test)]
                    attempt.test_gate(CommitStage::Staged);
                    // Do not publish into a directory moved or replaced after
                    // the initial descriptor walk.
                    let current = open_target(policy, patcher, &target)?;
                    if current.key != opened.key || current.stamp != opened.stamp {
                        return Err(io::ErrorKind::WouldBlock.into());
                    }
                    Ok(())
                },
            )
        })();
        match result {
            Ok(_) => edit_tool_outcome(
                ExecutionStatus::Succeeded,
                EffectState::KnownApplied,
                "patched assigned file",
            ),
            Err(error) => {
                let conflict = matches!(
                    error.message(),
                    "assigned file changed since its last confirmed version"
                        | "patch did not match exactly once"
                );
                attempt.failed(if conflict {
                    EditOutcome::Conflict
                } else {
                    EditOutcome::Failed
                });
                edit_tool_outcome(
                    match error.category() {
                        ErrorCategory::Cancelled => ExecutionStatus::Cancelled,
                        ErrorCategory::Timeout => ExecutionStatus::TimedOut,
                        _ => ExecutionStatus::Failed,
                    },
                    EffectState::KnownNotApplied,
                    error.message(),
                )
            }
        }
    }
}

fn edit_error(category: ErrorCategory, message: &'static str) -> AgentError {
    AgentError::new(category, message, RetryGuidance::DoNotRetry).expect("static edit error")
}

fn edit_tool_outcome(status: ExecutionStatus, effect: EffectState, text: &str) -> ToolOutcome {
    ToolOutcome::new(status, effect, Evidence::HostObserved, text, false)
        .expect("static patch result")
}

#[cfg(test)]
mod tests {
    use super::*;
    use nxa_core::{
        ApprovedScope, CallId, M0_REVISION, NormalizedArgs, RunId, SessionId, ToolId, TurnId,
    };
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::{self, Receiver, SyncSender};
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(5);

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "nxa-edit-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&root).unwrap();
            for name in ["front.txt", "back.txt", "tests.txt"] {
                std::fs::write(root.join(name), "before").unwrap();
            }
            Self(root.canonicalize().unwrap())
        }

        fn contents(&self, name: &str) -> String {
            std::fs::read_to_string(self.0.join(name)).unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn context(scope: &str) -> ToolContext {
        ToolContext::new(
            4096,
            Duration::ZERO,
            false,
            ApprovedScope::new(scope).unwrap(),
        )
        .unwrap()
        .with_source_scope(
            SessionId::new("test-session").unwrap(),
            RunId::new("test-run").unwrap(),
        )
    }

    fn call(tool: &str, args: serde_json::Value) -> ToolCall {
        ToolCall::new(
            RunId::new("test-run").unwrap(),
            TurnId::new("test-turn").unwrap(),
            CallId::new("test-call").unwrap(),
            ToolId::new(tool, M0_REVISION).unwrap(),
            NormalizedArgs::new(args.to_string()).unwrap(),
        )
    }

    fn patch(port: &ProjectPatch, name: &str, old: &str, new: &str) -> ToolOutcome {
        port.execute(
            &call(
                "host_patch",
                serde_json::json!({"path": name, "old_text":old, "new_text":new}),
            ),
            &context("helper:patch"),
        )
    }

    fn activate(lease: &Lease) {
        lease.activate(Instant::now() + WAIT).unwrap();
    }

    fn gate(lease: &Lease, wanted: CommitStage) -> (Receiver<()>, SyncSender<()>) {
        let (ready, reached) = mpsc::sync_channel(1);
        let (resume, blocked) = mpsc::sync_channel(1);
        let blocked = Mutex::new(blocked);
        *lease.gate.lock().unwrap() = Some(Arc::new(move |stage| {
            if stage == wanted {
                ready.send(()).unwrap();
                blocked.lock().unwrap().recv_timeout(WAIT).unwrap();
            }
        }));
        (reached, resume)
    }

    #[test]
    fn helper_edits_overlap_at_replacement_and_parent_can_write_a_third_file() {
        let root = Fixture::new();
        let table = MutationOwnership::default();
        let project = EditProject::bind(&root.0, table.clone()).unwrap();
        let second_session = EditProject::bind(&root.0, table.clone()).unwrap();
        let ctx = context("helper:patch");
        let (front, first) = prepare_patch(&project, &["front.txt"], &ctx).unwrap();
        let (back, second) = prepare_patch(&second_session, &["back.txt"], &ctx).unwrap();
        let (_, refused) =
            prepare_patch(&second_session, &["tests.txt", "front.txt"], &ctx).unwrap();
        activate(&first);
        activate(&second);
        assert!(refused.activate(Instant::now() + WAIT).is_err());
        let (reached_front, resume_front) = gate(&first, CommitStage::Admitted);
        let (reached_back, resume_back) = gate(&second, CommitStage::Admitted);
        let a = std::thread::spawn(move || patch(&front, "front.txt", "before", "frontend"));
        let b = std::thread::spawn(move || patch(&back, "back.txt", "before", "backend"));
        reached_front.recv_timeout(WAIT).unwrap();
        reached_back.recv_timeout(WAIT).unwrap();
        assert_eq!(first.effects()[0].last_outcome, EditOutcome::Unconfirmed);
        assert_eq!(second.effects()[0].last_outcome, EditOutcome::Unconfirmed);

        let parent = crate::development_tools_with_ownership(
            &root.0,
            &Default::default(),
            Some(table.clone()),
        )
        .unwrap();
        for name in ["host_write", "host_patch"] {
            let tool = parent
                .iter()
                .find(|tool| tool.port().describe().id().name() == name)
                .unwrap();
            let invoke = |file| {
                let args = if name == "host_write" {
                    serde_json::json!({"path":file,"content":"test"})
                } else {
                    serde_json::json!({"path":file,"old_text":"test","new_text":"tests"})
                };
                tool.port().execute(
                    &call(name, args),
                    &context(&format!("path:{}", root.0.join(file).display())),
                )
            };
            assert_eq!(invoke("front.txt").status(), ExecutionStatus::Denied);
            assert_eq!(invoke("tests.txt").status(), ExecutionStatus::Succeeded);
        }
        assert_eq!(root.contents("tests.txt"), "tests");
        assert_eq!(root.contents("front.txt"), "before");
        assert_eq!(root.contents("back.txt"), "before");
        resume_front.send(()).unwrap();
        resume_back.send(()).unwrap();
        assert_eq!(a.join().unwrap().effect(), EffectState::KnownApplied);
        assert_eq!(b.join().unwrap().effect(), EffectState::KnownApplied);
        assert_eq!(root.contents("front.txt"), "frontend");
        assert_eq!(root.contents("back.txt"), "backend");
        first.revoke();
        second.revoke();

        // The other admission order: a participating mutation's RAII claim
        // excludes a whole Helper set, even when reached from a second root.
        let key = second_session.open_for_test("front.txt").key;
        let mutation = table.claim_mutation(key).unwrap();
        assert!(refused.activate(Instant::now() + WAIT).is_err());
        drop(mutation);
        activate(&refused);
    }

    impl EditProject {
        fn open_for_test(&self, file: &str) -> OpenTarget {
            open_target(&self.policy, &self.patcher, &self.root().join(file)).unwrap()
        }
    }

    #[test]
    fn helper_edit_revocation_is_ordered_before_or_after_admitted_rename() {
        for stage in [CommitStage::Staged, CommitStage::Admitted] {
            let root = Fixture::new();
            let table = MutationOwnership::default();
            let project = EditProject::bind(&root.0, table.clone()).unwrap();
            let (port, lease) = prepare_patch(
                &project,
                &["front.txt", "back.txt"],
                &context("helper:patch"),
            )
            .unwrap();
            activate(&lease);
            assert_eq!(
                patch(&port, "front.txt", "before", "first").effect(),
                EffectState::KnownApplied
            );
            let (reached, resume) = gate(&lease, stage);
            let worker = std::thread::spawn(move || {
                let result = patch(&port, "back.txt", "before", "second");
                assert_eq!(
                    patch(&port, "front.txt", "first", "must not write").status(),
                    ExecutionStatus::Denied
                );
                result
            });
            reached.recv_timeout(WAIT).unwrap();
            lease.revoke();
            assert_eq!(lease.effects()[0].applied_patches, 1);
            assert_eq!(lease.effects()[1].last_outcome, EditOutcome::Unconfirmed);
            let key = project.open_for_test("back.txt").key;
            assert!(
                table.claim_mutation(key.clone()).is_err(),
                "the worker still holds its claim"
            );
            resume.send(()).unwrap();
            let result = worker.join().unwrap();
            assert!(table.claim_mutation(key).is_ok());
            assert_eq!(root.contents("front.txt"), "first");
            if stage == CommitStage::Admitted {
                assert_eq!(result.effect(), EffectState::KnownApplied);
                assert_eq!(root.contents("back.txt"), "second");
                assert_eq!(lease.effects()[1].last_outcome, EditOutcome::Applied);
            } else {
                assert_eq!(result.effect(), EffectState::KnownNotApplied);
                assert_eq!(root.contents("back.txt"), "before");
                assert_eq!(lease.effects()[1].last_outcome, EditOutcome::Failed);
            }
        }
    }

    #[test]
    fn helper_edit_commit_cannot_outlive_its_deadline_or_follow_a_replaced_root() {
        let fixture = Fixture::new();
        let anchored = fixture.0.join("bound");
        std::fs::create_dir(&anchored).unwrap();
        std::fs::write(anchored.join("file.txt"), "before").unwrap();
        let project = EditProject::bind(&anchored, MutationOwnership::default()).unwrap();
        let ctx = context("helper:patch");
        let (port, lease) = prepare_patch(&project, &["file.txt"], &ctx).unwrap();
        activate(&lease);
        {
            let attempt = lease.begin("file.txt", &ctx).unwrap();
            lease.state.lock().unwrap().deadline = Some(Instant::now());
            assert_eq!(
                attempt.admit_commit(&ctx).unwrap_err().kind(),
                io::ErrorKind::Interrupted
            );
        }
        assert_eq!(
            patch(&port, "file.txt", "before", "not allowed").status(),
            ExecutionStatus::Denied
        );
        lease.revoke();
        let (port, lease) = prepare_patch(&project, &["file.txt"], &ctx).unwrap();
        activate(&lease);
        let moved = fixture.0.join("moved");
        std::fs::rename(&anchored, &moved).unwrap();
        std::fs::create_dir(&anchored).unwrap();
        std::fs::write(anchored.join("file.txt"), "before").unwrap();
        assert!(!project.is_current());
        assert_eq!(
            patch(&port, "file.txt", "before", "not allowed").effect(),
            EffectState::KnownNotApplied
        );
        assert_eq!(lease.effects()[0].last_outcome, EditOutcome::Conflict);
        assert_eq!(
            std::fs::read_to_string(anchored.join("file.txt")).unwrap(),
            "before"
        );
        assert_eq!(
            std::fs::read_to_string(moved.join("file.txt")).unwrap(),
            "before"
        );
    }

    #[test]
    fn helper_edits_refuse_unsafe_targets_aliases_and_stale_or_ambiguous_patches() {
        let root = Fixture::new();
        for file in [
            ".env",
            "dir/payload",
            ".git/HEAD",
            "gitdata/HEAD",
            ".nxa-write-fixture",
        ] {
            let target = root.0.join(file);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, "before").unwrap();
        }
        for dir in ["gitdata/refs", "gitdata/objects"] {
            std::fs::create_dir(root.0.join(dir)).unwrap();
        }
        std::fs::write(root.0.join("invalid"), b"\0\xff").unwrap();
        std::os::unix::fs::symlink("dir", root.0.join("via_dir")).unwrap();
        std::os::unix::fs::symlink("front.txt", root.0.join("via_file")).unwrap();
        std::fs::hard_link(root.0.join("tests.txt"), root.0.join("hard")).unwrap();
        let table = MutationOwnership::default();
        let project = EditProject::bind(&root.0, table.clone()).unwrap();
        let ctx = context("helper:patch");
        for refused in [
            "",
            "/front.txt",
            "dir/../front.txt",
            "./front.txt",
            "../outside",
            ".env",
            ".git/HEAD",
            "gitdata/HEAD",
            ".nxa-write-fixture",
            "via_dir/payload",
            "via_file",
            "hard",
            "tests.txt",
            "invalid",
            "missing",
        ] {
            assert!(project.prepare(&[refused], &ctx).is_err(), "{refused}");
        }
        assert!(project.prepare(&[], &ctx).is_err());
        assert!(project.prepare(&["front.txt"; 9], &ctx).is_err());
        assert!(project.prepare(&["front.txt", "front.txt"], &ctx).is_err());
        if root.0.join("FRONT.txt").exists() {
            assert!(project.prepare(&["front.txt", "FRONT.txt"], &ctx).is_err());
            let (_, owner) = prepare_patch(&project, &["FRONT.txt"], &ctx).unwrap();
            activate(&owner);
            assert!(
                table
                    .claim_mutation(project.open_for_test("front.txt").key)
                    .is_err()
            );
            owner.revoke();
        }
        let (port, lease) = prepare_patch(&project, &["front.txt", "back.txt"], &ctx).unwrap();
        activate(&lease);
        assert_eq!(
            patch(&port, "front.txt", "before", "updated updated").effect(),
            EffectState::KnownApplied
        );
        assert_eq!(
            patch(&port, "front.txt", "updated updated", "aaa").effect(),
            EffectState::KnownApplied
        );
        assert_eq!(
            patch(&port, "front.txt", "aa", "ambiguous").effect(),
            EffectState::KnownNotApplied
        );
        assert_eq!(root.contents("front.txt"), "aaa");
        assert_eq!(
            lease.effects()[0],
            EditEffect {
                path: "front.txt".into(),
                applied_patches: 2,
                last_outcome: EditOutcome::Conflict
            }
        );
        std::fs::write(root.0.join("back.txt"), "before externally").unwrap();
        assert_eq!(
            patch(&port, "back.txt", "before", "stale").effect(),
            EffectState::KnownNotApplied
        );
        assert_eq!(root.contents("back.txt"), "before externally");
        assert_eq!(lease.effects()[1].last_outcome, EditOutcome::Conflict);
        lease.revoke();
    }
}
