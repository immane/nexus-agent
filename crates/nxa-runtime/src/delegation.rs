//! Run-owned, in-memory supervision of background Helpers.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use nxa_core::provider::{ChildCompletion, ChildStatus};
use nxa_core::{
    CancelCommand, EventPayload, RequestId, RunId, RunOutcome, SessionId, SubmitCommand, Usage,
};
use nxa_permissions::{EditAuthority, EditEffect};
use tokio::sync::watch;

use crate::{EventStreams, Runtime};

pub(crate) const MAX_BRIEF_BYTES: usize = 4096;
pub(crate) const MAX_RESULT_BYTES: usize = ChildCompletion::MAX_TEXT_BYTES;

type WorkerId = (RunId, RequestId);
#[derive(Default)]
struct Workers {
    jobs: HashMap<WorkerId, Arc<Job>>,
    stopped: bool,
}

#[derive(Default)]
pub(crate) struct ExplorationWorkers(Arc<Mutex<Workers>>);

impl ExplorationWorkers {
    pub(crate) fn track(
        &self,
        parent: RunId,
        id: RequestId,
        job: Arc<Job>,
        deadline: Instant,
    ) -> Result<ExplorationWorker, &'static str> {
        let key = (parent, id);
        let mut workers = self.0.lock().expect("child workers lock");
        if workers.stopped {
            return Err("Helper workers are shutting down");
        }
        // This unique job, registered under its host run/call identity,
        // owns the lease. No model-supplied name participates in ownership.
        if let Some(authority) = &job.authority {
            authority.activate(deadline)?;
        }
        workers.jobs.insert(key.clone(), job);
        Ok(ExplorationWorker {
            workers: self.0.clone(),
            key,
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.0.lock().expect("child workers lock").jobs.len()
    }

    pub(crate) fn get(&self, parent: &RunId, job: &RequestId) -> Option<Arc<Job>> {
        self.0
            .lock()
            .expect("child workers lock")
            .jobs
            .get(&(parent.clone(), job.clone()))
            .cloned()
    }

    pub(crate) fn stop(&self) {
        let mut workers = self.0.lock().expect("child workers lock");
        workers.stopped = true;
        for job in workers.jobs.values() {
            job.stop();
        }
    }
}

pub(crate) struct ExplorationWorker {
    workers: Arc<Mutex<Workers>>,
    key: WorkerId,
}

impl Drop for ExplorationWorker {
    fn drop(&mut self) {
        if let Some(job) = self
            .workers
            .lock()
            .expect("child workers lock")
            .jobs
            .remove(&self.key)
        {
            job.revoke_edits();
        }
    }
}

/// Terminal Helper output. Non-completed jobs return no reply text, but can
/// still carry effects.
#[derive(Debug, PartialEq, Eq)]
pub struct ExplorationResult {
    /// Runtime outcome; no tool effects are implied.
    pub outcome: RunOutcome,
    /// Whether the supervisor's wall-clock deadline triggered cancellation.
    pub timed_out: bool,
    /// Accepted final answer, not streamed scratch text.
    pub text: String,
    /// The result was cut to its finite byte budget.
    pub truncated: bool,
    /// Whether the caller must validate a structured proposal before display.
    pub role: ExplorationRole,
    /// Child inference usage, kept separate from the parent's counters.
    pub usage: Option<Usage>,
    /// Host-observed per-file receipts, never generated from child prose.
    pub edits: Vec<EditEffect>,
}

/// Bounded display-only text. It does not take part in delivery or model context.
#[derive(Clone, Debug, Default)]
pub struct ExplorationPreview {
    /// `None` while the child is still running.
    pub status: Option<ChildStatus>,
    /// Latest Explore reply; raw Propose output is never previewed.
    pub text: String,
    /// The visible reply reached its byte limit.
    pub truncated: bool,
    /// Live host-observed effects, even after collection or cancellation.
    pub edits: Vec<EditEffect>,
}

/// Which instructions to give the child. Edit also requires a host lease.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ExplorationRole {
    /// Return a short investigation result.
    #[default]
    Explore,
    /// Return one suggested replacement, never a workspace mutation.
    Propose,
    /// Patch only the files assigned by the host.
    Edit,
}

impl ExplorationResult {
    /// The terminal classification shared by explicit and automatic delivery.
    pub fn status(&self) -> ChildStatus {
        if self.timed_out {
            return ChildStatus::TimedOut;
        }
        match self.outcome {
            RunOutcome::Completed => ChildStatus::Completed,
            RunOutcome::Refused => ChildStatus::Refused,
            RunOutcome::Failed => ChildStatus::Failed,
            RunOutcome::Cancelled => ChildStatus::Cancelled,
            RunOutcome::LimitReached => ChildStatus::LimitReached,
        }
    }

    /// Parses one bounded exact replacement from a successful Propose job.
    /// The host still has to validate the referenced project file.
    pub fn proposal(&self) -> Option<ExplorationProposal> {
        if self.role != ExplorationRole::Propose
            || self.status() != ChildStatus::Completed
            || self.truncated
        {
            return None;
        }
        ExplorationProposal::parse(&self.text)
    }
}

/// Structured suggestion, not permission to modify a file.
#[derive(Debug)]
pub struct ExplorationProposal {
    /// Project-relative file.
    pub path: String,
    /// Exact existing text.
    pub old_text: String,
    /// Suggested replacement.
    pub new_text: String,
}

impl ExplorationProposal {
    fn parse(text: &str) -> Option<Self> {
        use std::path::{Component, Path};

        let value = nxa_validation::parse_object(text, MAX_RESULT_BYTES).ok()?;
        let fields = value.as_object()?;
        if fields.len() != 3 {
            return None;
        }
        let path = fields.get("path")?.as_str()?.to_owned();
        let old_text = fields.get("old_text")?.as_str()?.to_owned();
        let new_text = fields.get("new_text")?.as_str()?.to_owned();
        if path.is_empty()
            || path.len() > 1024
            || path.contains(['\0', '\\'])
            || !Path::new(&path)
                .components()
                .all(|component| matches!(component, Component::Normal(_)))
            || old_text.is_empty()
            || old_text.len() > 4096
            || new_text.len() > 4096
            || old_text == new_text
        {
            return None;
        }
        Some(Self {
            path,
            old_text,
            new_text,
        })
    }
}
/// How a child result may be collected.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ExplorationDelivery {
    /// Only an explicit wait may collect this result.
    #[default]
    Await,
    /// Offer at the next safe request boundary of the originating parent.
    Steer,
    /// Offer only after the originating parent completes successfully.
    Queue,
}

/// Result of waiting for a job owned by the supplied parent run.
#[derive(Debug, PartialEq, Eq)]
pub enum ExplorationWait {
    /// This caller consumed the result.
    Finished(ExplorationResult),
    /// The result was already claimed.
    Collected,
    /// The parent stopped waiting; the child may still be draining.
    ParentStopped,
    /// The job isn't owned by the current parent.
    Unknown,
    /// The wait expired without claiming a result.
    TimedOut,
}

#[derive(Default)]
pub(crate) struct Explorations {
    jobs: HashMap<RequestId, Arc<Job>>,
    steering: Vec<RequestId>,
}

impl Explorations {
    pub(crate) fn get(&self, id: &RequestId) -> Option<Arc<Job>> {
        self.jobs.get(id).cloned()
    }

    pub(crate) fn insert(&mut self, id: RequestId, job: Arc<Job>, delivery: ExplorationDelivery) {
        if delivery == ExplorationDelivery::Steer {
            self.steering.push(id.clone());
        }
        self.jobs.insert(id, job);
    }

    pub(crate) fn cancel_all(&self) {
        for job in self.jobs.values() {
            job.stop();
        }
    }

    pub(crate) fn parent_completed(&self) {
        for job in self.jobs.values() {
            job.parent_completed.send_replace(true);
        }
    }

    pub(crate) fn cancel_edits(&self) {
        for job in self.jobs.values().filter(|job| job.authority.is_some()) {
            job.stop();
        }
    }

    pub(crate) fn has_steering(&self) -> bool {
        !self.steering.is_empty()
    }

    /// Offers completed jobs in registration order without waiting for pending jobs.
    pub(crate) fn steer(
        &mut self,
        parent: &RunId,
        mut accept: impl FnMut(ChildCompletion) -> bool,
    ) {
        self.steering.retain(|id| {
            let job = &self.jobs[id];
            matches!(
                job.try_deliver(|result| {
                    ChildCompletion::new(
                        parent.clone(),
                        id.clone(),
                        result.status(),
                        result.text.clone(),
                        result.truncated,
                    )
                    .map(|item| {
                        result
                            .usage
                            .map_or(item.clone(), |usage| item.with_usage(usage))
                    })
                    .is_ok_and(&mut accept)
                }),
                ExplorationClaim::Pending | ExplorationClaim::Deferred
            )
        });
    }
}

enum Completion {
    Pending,
    Finished(ExplorationResult),
    Collected,
    ParentStopped,
}

/// Outcome of a synchronous attempt to hand a child result to the inbox.
#[derive(Debug, PartialEq, Eq)]
pub enum ExplorationClaim {
    /// The job has not finished.
    Pending,
    /// The inbox declined the handoff; the result remains available.
    Deferred,
    /// The inbox accepted and consumed the result.
    Accepted,
    /// Another delivery path has already consumed the result.
    Collected,
    /// The parent stopped and no result can be delivered.
    ParentStopped,
    /// The runtime no longer knows this parent or job.
    Unknown,
}

/// Parent state at the moment of an inbox offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorationParent {
    /// The originating run is still active.
    Active,
    /// The originating run finished successfully and no newer run is active.
    IdleAfterSuccess,
    /// A newer run is active; delivery must not steer that run.
    NewerRunActive,
}

pub(crate) struct Job {
    cancel: watch::Sender<bool>,
    completion: watch::Sender<Completion>,
    parent_completed: watch::Sender<bool>,
    preview: Mutex<ExplorationPreview>,
    authority: Option<Arc<dyn EditAuthority>>,
}

/// A non-consuming notification and atomic claim for automatic queue delivery.
#[derive(Clone)]
pub struct ExplorationHandoff(Arc<Job>);

impl ExplorationHandoff {
    pub(crate) fn new(job: Arc<Job>) -> Self {
        Self(job)
    }

    /// Waits for successful parent completion and an unclaimed child result.
    pub async fn ready(&self) -> bool {
        let mut parent = self.0.parent_completed.subscribe();
        let mut completion = self.0.completion.subscribe();
        loop {
            match &*completion.borrow_and_update() {
                Completion::Finished(_) if *parent.borrow_and_update() => return true,
                Completion::Collected | Completion::ParentStopped => return false,
                _ => {}
            }
            tokio::select! {
                _ = parent.changed() => {}
                _ = completion.changed() => {}
            }
        }
    }

    /// Claims only if the parent succeeded and the inbox accepts the result.
    pub fn offer(&self, accept: impl FnOnce(&ExplorationResult) -> bool) -> ExplorationClaim {
        if !*self.0.parent_completed.borrow() {
            return ExplorationClaim::Deferred;
        }
        self.0.try_deliver(accept)
    }

    /// Drops an unclaimed result at the end of its handoff window.
    pub fn expire(&self) -> bool {
        self.offer(|_| true) == ExplorationClaim::Accepted
    }
}

impl Job {
    #[cfg(test)]
    pub(crate) fn new() -> Arc<Self> {
        Self::with_authority(None)
    }

    pub(crate) fn with_authority(authority: Option<Arc<dyn EditAuthority>>) -> Arc<Self> {
        Arc::new(Self {
            cancel: watch::channel(false).0,
            completion: watch::channel(Completion::Pending).0,
            parent_completed: watch::channel(false).0,
            preview: Mutex::default(),
            authority,
        })
    }

    fn stop(&self) {
        self.revoke_edits();
        self.completion.send_modify(|state| {
            if !(self.authority.is_some() && matches!(state, Completion::Collected)) {
                *state = Completion::ParentStopped;
            }
            let mut preview = self.preview.lock().expect("child preview lock");
            if preview.status.is_none() {
                preview.status = Some(ChildStatus::Cancelled);
                if self.authority.is_none() {
                    preview.text.clear();
                    preview.truncated = false;
                }
            }
        });
        self.cancel.send_replace(true);
    }

    pub(crate) fn preview(&self) -> ExplorationPreview {
        let mut preview = self.preview.lock().expect("child preview lock").clone();
        preview.edits = self.effects();
        preview
    }

    fn revoke_edits(&self) {
        if let Some(authority) = &self.authority {
            authority.revoke();
        }
    }

    fn effects(&self) -> Vec<EditEffect> {
        self.authority
            .as_ref()
            .map_or_else(Vec::new, |authority| authority.effects())
    }

    fn append_preview(&self, text: &str, new_turn: bool) {
        let mut preview = self.preview.lock().expect("child preview lock");
        if preview.status.is_some() {
            return;
        }
        if new_turn {
            preview.text.clear();
            preview.truncated = false;
        }
        if !preview.truncated {
            let remaining = MAX_RESULT_BYTES - preview.text.len();
            let end = text.floor_char_boundary(text.len().min(remaining));
            preview.text.push_str(&text[..end]);
            preview.truncated = end < text.len();
        }
    }

    pub(crate) fn finish(&self, result: ExplorationResult) {
        self.completion.send_if_modified(|state| {
            if matches!(state, Completion::Pending) {
                let mut preview = self.preview.lock().expect("child preview lock");
                preview.status = Some(result.status());
                if result.role == ExplorationRole::Explore
                    || (result.role == ExplorationRole::Edit && !result.text.is_empty())
                {
                    preview.text.clone_from(&result.text);
                    preview.truncated = result.truncated;
                } else if result.role == ExplorationRole::Propose {
                    preview.text.clear();
                    preview.truncated = false;
                }
                *state = Completion::Finished(result);
                true
            } else {
                false
            }
        });
    }

    /// Claims under the same lock as cancellation and explicit waits. Admission
    /// must be synchronous, local, and must not re-enter the job. A declined
    /// handoff retains the payload for another attempt or explicit wait.
    pub(crate) fn try_deliver(
        &self,
        accept: impl FnOnce(&ExplorationResult) -> bool,
    ) -> ExplorationClaim {
        if self.authority.is_some() {
            return ExplorationClaim::Deferred;
        }
        self.claim(accept).0
    }

    fn claim(
        &self,
        accept: impl FnOnce(&ExplorationResult) -> bool,
    ) -> (ExplorationClaim, Option<ExplorationResult>) {
        use ExplorationClaim as Claim;

        let mut claim = Claim::Pending;
        let mut collected = None;
        self.completion.send_if_modified(|state| {
            claim = match state {
                Completion::Pending => Claim::Pending,
                Completion::Collected => Claim::Collected,
                Completion::ParentStopped => Claim::ParentStopped,
                Completion::Finished(result) if accept(result) => {
                    let Completion::Finished(result) =
                        std::mem::replace(state, Completion::Collected)
                    else {
                        unreachable!("matched finished state");
                    };
                    collected = Some(result);
                    Claim::Accepted
                }
                Completion::Finished(_) => Claim::Deferred,
            };
            claim == Claim::Accepted
        });
        (claim, collected)
    }

    #[cfg(test)]
    async fn take(&self) -> ExplorationWait {
        self.take_until(None).await
    }

    pub(crate) async fn take_until(&self, deadline: Option<Instant>) -> ExplorationWait {
        use ExplorationClaim as Claim;

        let mut receiver = self.completion.subscribe();
        loop {
            let active = || deadline.is_none_or(|deadline| Instant::now() < deadline);
            if !active() {
                return ExplorationWait::TimedOut;
            }
            let (claim, result) = self.claim(|_| active());
            match claim {
                Claim::Accepted => {
                    let mut result = result.expect("claim accepted result");
                    result.edits = self.effects();
                    return ExplorationWait::Finished(result);
                }
                Claim::Collected => return ExplorationWait::Collected,
                Claim::ParentStopped => return ExplorationWait::ParentStopped,
                Claim::Deferred => return ExplorationWait::TimedOut,
                Claim::Unknown => unreachable!("explicit wait owns the job"),
                Claim::Pending => {
                    if let Some(deadline) = deadline {
                        tokio::select! {
                            biased;
                            _ = tokio::time::sleep_until(deadline.into()) => return ExplorationWait::TimedOut,
                            _ = receiver.changed() => {}
                        }
                    } else {
                        let _ = receiver.changed().await;
                    }
                }
            }
        }
    }

    pub(crate) async fn run(
        self: Arc<Self>,
        runtime: Runtime,
        streams: EventStreams,
        command: SubmitCommand,
        deadline: Instant,
        _worker: ExplorationWorker,
        role: ExplorationRole,
    ) {
        let mut cancellation = self.cancel.subscribe();
        let session = command.session.clone();
        let timed_out = Instant::now() >= deadline;
        let result = if *cancellation.borrow() || timed_out {
            stopped(RunOutcome::Cancelled, timed_out)
        } else if let Some(run) = runtime.submit(command).await.run().cloned() {
            let EventStreams {
                mut control,
                mut data,
            } = streams;
            let terminal = runtime.wait_for_terminal(&run);
            tokio::pin!(terminal);
            let mut stop = None;
            let mut control_open = true;
            let mut data_open = true;
            let mut usage = None;
            let mut preview_turn = None;
            let outcome = loop {
                tokio::select! {
                    result = &mut terminal => break result.unwrap_or(RunOutcome::Failed),
                    _ = async { let _ = cancellation.wait_for(|value| *value).await; }, if stop.is_none() => {
                        stop = Some(false);
                        let _ = runtime.cancel(CancelCommand {
                            request: RequestId::new("exploration-cancel").expect("valid request"),
                            run: run.clone(),
                        }).await;
                    }
                    _ = tokio::time::sleep_until(deadline.into()), if stop.is_none() => {
                        stop = Some(true);
                        self.revoke_edits();
                        let _ = runtime.cancel(CancelCommand {
                            request: RequestId::new("exploration-timeout").expect("valid request"),
                            run: run.clone(),
                        }).await;
                    }
                    // The child must be able to publish even if nobody awaits it.
                    event = control.recv(), if control_open => {
                        if let Some(event) = &event
                            && let nxa_core::EventPayload::UsageUpdated(observed) = event.payload()
                        {
                            usage = Some(*observed);
                        }
                        control_open = event.is_some();
                    }
                    event = data.recv(), if data_open => {
                        if role != ExplorationRole::Propose
                            && let Some(event) = &event
                            && let EventPayload::AssistantTextDelta(fragment) = event.payload()
                        {
                            let new_turn = preview_turn.as_ref() != Some(&fragment.turn);
                            self.append_preview(&fragment.text, new_turn);
                            if new_turn {
                                preview_turn = Some(fragment.turn.clone());
                            }
                        }
                        data_open = event.is_some();
                    }
                }
            };
            while let Ok(event) = control.try_recv() {
                if let EventPayload::UsageUpdated(observed) = event.payload() {
                    usage = Some(*observed);
                }
            }
            let mut result = if let Some(timed_out) = stop {
                stopped(RunOutcome::Cancelled, timed_out)
            } else if outcome == RunOutcome::Completed {
                completed(&runtime, &session).await
            } else {
                stopped(outcome, false)
            };
            result.usage = usage;
            result
        } else {
            stopped(RunOutcome::Failed, false)
        };
        self.revoke_edits();
        self.finish(ExplorationResult { role, ..result });
        runtime.wait_for_worker_exit().await;
    }
}

fn stopped(outcome: RunOutcome, timed_out: bool) -> ExplorationResult {
    ExplorationResult {
        outcome,
        timed_out,
        text: String::new(),
        truncated: false,
        role: ExplorationRole::Explore,
        usage: None,
        edits: Vec::new(),
    }
}

async fn completed(runtime: &Runtime, session: &SessionId) -> ExplorationResult {
    let Some((text, truncated)) = runtime.exploration_answer(session, MAX_RESULT_BYTES).await
    else {
        return stopped(RunOutcome::Failed, false);
    };
    ExplorationResult {
        outcome: RunOutcome::Completed,
        timed_out: false,
        text,
        truncated,
        role: ExplorationRole::Explore,
        usage: None,
        edits: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    struct EditProbe {
        active: AtomicBool,
        effects: Mutex<Vec<EditEffect>>,
    }

    impl EditAuthority for EditProbe {
        fn project(&self) -> &std::path::Path {
            std::path::Path::new("/project")
        }

        fn activate(&self, _: Instant) -> Result<(), &'static str> {
            self.active.store(true, Ordering::Release);
            Ok(())
        }

        fn revoke(&self) {
            self.active.store(false, Ordering::Release);
        }

        fn effects(&self) -> Vec<EditEffect> {
            self.effects.lock().unwrap().clone()
        }
    }

    #[tokio::test]
    async fn helper_collect_timeout_does_not_consume_or_revoke_a_job() {
        use nxa_permissions::EditOutcome;

        let authority = Arc::new(EditProbe {
            active: AtomicBool::new(false),
            effects: Mutex::new(vec![EditEffect {
                path: "file.txt".into(),
                applied_patches: 1,
                last_outcome: EditOutcome::Unconfirmed,
            }]),
        });
        let workers = ExplorationWorkers::default();
        let parent = RunId::new("parent").unwrap();
        let id = RequestId::new("job").unwrap();
        let job = Job::with_authority(Some(authority.clone()));
        let worker = workers
            .track(
                parent.clone(),
                id.clone(),
                job.clone(),
                Instant::now() + Duration::from_secs(1),
            )
            .unwrap();
        assert_eq!(
            job.take_until(Some(Instant::now())).await,
            ExplorationWait::TimedOut
        );
        assert!(authority.active.load(Ordering::Acquire));
        job.revoke_edits();
        job.finish(ExplorationResult {
            role: ExplorationRole::Edit,
            ..stopped(RunOutcome::Failed, false)
        });
        assert_eq!(
            job.try_deliver(|_| panic!("Edit cannot hand off")),
            ExplorationClaim::Deferred
        );
        assert_eq!(
            job.take_until(Some(Instant::now())).await,
            ExplorationWait::TimedOut
        );
        let ExplorationWait::Finished(result) = job.take().await else {
            panic!("result must remain claimable")
        };
        assert_eq!(result.edits, job.preview().edits);
        assert_eq!(result.edits[0].last_outcome, EditOutcome::Unconfirmed);
        assert_eq!(job.take().await, ExplorationWait::Collected);
        // The running supervisor retains display evidence even after the
        // claimable payload has been consumed.
        authority.effects.lock().unwrap()[0].last_outcome = EditOutcome::Conflict;
        assert_eq!(
            workers.get(&parent, &id).unwrap().preview().edits[0].last_outcome,
            EditOutcome::Conflict
        );
        drop(worker);
        assert_eq!(workers.len(), 0);
    }

    #[tokio::test]
    async fn helper_shutdown_revokes_and_blocks_new_registrations_without_waiting() {
        let workers = ExplorationWorkers::default();
        let authority = Arc::new(EditProbe {
            active: AtomicBool::new(false),
            effects: Mutex::default(),
        });
        let parent = RunId::new("parent").unwrap();
        let id = RequestId::new("job").unwrap();
        let job = Job::with_authority(Some(authority.clone()));
        let deadline = Instant::now() + Duration::from_secs(1);
        let _pending = workers
            .track(parent.clone(), id.clone(), job.clone(), deadline)
            .unwrap();
        job.append_preview("partial response", true);
        workers.stop();
        assert!(!authority.active.load(Ordering::Acquire));
        assert!(workers.track(parent, id, job.clone(), deadline).is_err());
        assert_eq!(workers.len(), 1);
        assert_eq!(job.preview().status, Some(ChildStatus::Cancelled));
        assert_eq!(job.preview().text, "partial response");
        assert_eq!(job.take().await, ExplorationWait::ParentStopped);
    }

    #[test]
    fn exploration_preview_bounds_utf8_resets_between_turns_and_hides_proposals() {
        let job = Job::new();
        job.append_preview(&"a".repeat(MAX_RESULT_BYTES - 1), true);
        job.append_preview("中", false);
        assert_eq!(job.preview().text.len(), MAX_RESULT_BYTES - 1);
        assert!(job.preview().truncated);
        job.append_preview("next turn", true);
        assert_eq!(job.preview().text, "next turn");
        assert!(!job.preview().truncated);
        job.finish(ExplorationResult {
            role: ExplorationRole::Propose,
            outcome: RunOutcome::Completed,
            text: "unverified proposal".into(),
            ..stopped(RunOutcome::Failed, false)
        });
        assert_eq!(job.preview().status, Some(ChildStatus::Completed));
        assert!(job.preview().text.is_empty());
    }

    #[tokio::test]
    async fn exploration_claim_retains_declined_handoff_for_explicit_wait() {
        let job = Job::new();
        assert_eq!(
            job.try_deliver(|_| panic!("pending result offered")),
            ExplorationClaim::Pending
        );
        job.finish(stopped(RunOutcome::Refused, false));
        assert_eq!(job.try_deliver(|_| false), ExplorationClaim::Deferred);
        assert_eq!(
            job.take().await,
            ExplorationWait::Finished(stopped(RunOutcome::Refused, false))
        );
        assert_eq!(
            job.try_deliver(|_| panic!("collected result offered twice")),
            ExplorationClaim::Collected
        );
    }

    #[tokio::test]
    async fn exploration_claim_races_explicit_wait_without_delivering_twice() {
        let job = Job::new();
        let waiter = tokio::spawn({
            let job = job.clone();
            async move { job.take().await }
        });
        job.finish(stopped(RunOutcome::Refused, false));
        let offer = job.try_deliver(|_| true);
        match offer {
            ExplorationClaim::Accepted => {
                assert_eq!(waiter.await.unwrap(), ExplorationWait::Collected)
            }
            ExplorationClaim::Collected => assert!(matches!(
                waiter.await.unwrap(),
                ExplorationWait::Finished(_)
            )),
            other => panic!("unexpected claim: {other:?}"),
        }
    }

    #[tokio::test]
    async fn exploration_claim_suppresses_results_on_both_sides_of_parent_stop() {
        for finish_first in [false, true] {
            let job = Job::new();
            if finish_first {
                job.finish(stopped(RunOutcome::Refused, false));
            }
            job.stop();
            if !finish_first {
                job.finish(stopped(RunOutcome::Failed, false));
            }
            assert_eq!(
                job.try_deliver(|_| panic!("stopped parent must not get a result")),
                ExplorationClaim::ParentStopped
            );
            assert_eq!(job.take().await, ExplorationWait::ParentStopped);
        }
    }
}
