//! Runtime adapter for a single project. Restored context comes only from
//! source records; operation evidence is never replayed.

use std::{ffi::OsStr, path::Path};

use nxa_core::{
    AgentError, EffectState, ModelContextItem, RunId, SessionCheckpoint, SessionId, SessionStore,
    SourceRecord, ToolIntentRecord, ToolOutcomeRecord,
    store::{MAX_SESSIONS, SessionMetadata},
};
use nxa_windows::ntfs::{PrivateLease, PrivateWriter};

use super::{
    MAX_STORE_BYTES, RecoveredSession, WindowsDesktopSelection, WindowsSessionSnapshots,
    capacity_error, journal, operations, snapshot_name, snapshot_stem, store_error,
};

const DELETED: &[u8] = b"nxa: session deleted\n";
// Each session can have an initial checkpoint, two journals, and a deletion
// marker. There are also three fixed administrative entries.
const SCAN_LIMIT: usize = 4 * MAX_SESSIONS + 3;

/// The private Windows session store held exclusively by one Server.
pub struct WindowsSessionStore {
    snapshots: WindowsSessionSnapshots,
    _lease: PrivateLease,
}

impl WindowsSessionStore {
    /// Bind history to the selected project's NTFS identity, not its display
    /// name or the shared `default` Web project ID.
    pub fn open_for_project(project: &Path) -> Result<Self, AgentError> {
        let (directory, lease) = nxa_windows::app_data::AppData::open_project_sessions(project)
            .map_err(|_| store_error("private Windows session store is unavailable or in use"))?;
        Self::open(WindowsSessionSnapshots { directory }, lease)
    }

    pub fn desktop_selection(&self) -> Result<WindowsDesktopSelection, AgentError> {
        WindowsDesktopSelection::open(&self.snapshots.directory)
            .map_err(|_| store_error("private Windows desktop selection is unavailable"))
    }

    fn open(snapshots: WindowsSessionSnapshots, lease: PrivateLease) -> Result<Self, AgentError> {
        let store = Self {
            snapshots,
            _lease: lease,
        };
        let writer = store.snapshots.writer()?;
        for name in store.names(&writer)? {
            if let Some(session) = session_from_leaf(&name, ".deleted") {
                store.finish_deletion(&writer, &session)?;
            }
        }
        drop(writer);
        Ok(store)
    }

    fn names(&self, writer: &PrivateWriter<'_>) -> Result<Vec<String>, AgentError> {
        let listing = writer
            .list(SCAN_LIMIT)
            .map_err(|_| store_error("private Windows sessions could not be listed"))?;
        if listing.truncated {
            return Err(capacity_error(
                "Windows session directory exceeds its entry limit",
            ));
        }
        Ok(listing
            .entries
            .into_iter()
            .filter(|entry| !entry.is_dir)
            .filter_map(|entry| entry.name.into_string().ok())
            .collect())
    }

    fn deleted(&self, session: &SessionId) -> Result<bool, AgentError> {
        match self
            .snapshots
            .directory
            .read(OsStr::new(&deleted_name(session)), DELETED.len())
        {
            Ok(None) => Ok(false),
            Ok(Some(bytes)) if bytes == DELETED => Ok(true),
            _ => Err(store_error(
                "Windows session deletion marker is unavailable",
            )),
        }
    }

    fn require_live(&self, session: &SessionId) -> Result<(), AgentError> {
        if self.deleted(session)? {
            return Err(store_error("session was deleted"));
        }
        Ok(())
    }

    fn history(&self, session: &SessionId, writing: bool) -> Result<RecoveredSession, AgentError> {
        self.require_live(session)?;
        let recovery = self
            .snapshots
            .recover(session)?
            .ok_or_else(|| store_error("session was not found"))?;
        if writing && recovery.has_incomplete_tail() {
            return Err(store_error(
                "Windows source history is incomplete; use a new session",
            ));
        }
        Ok(recovery.into_history())
    }

    fn finish_deletion(
        &self,
        writer: &PrivateWriter<'_>,
        session: &SessionId,
    ) -> Result<(), AgentError> {
        if !self.deleted(session)? {
            return Err(store_error("Windows session deletion marker is missing"));
        }
        for name in [
            journal::journal_name(session),
            operations::operation_name(session),
            snapshot_name(session),
        ] {
            let name = OsStr::new(&name);
            if let Some(bytes) = self
                .snapshots
                .directory
                .read(name, MAX_STORE_BYTES)
                .map_err(|_| deletion_error())?
            {
                writer
                    .prepare_retirement(name, &bytes)
                    .and_then(|file| file.retire())
                    .map_err(|_| deletion_error())?;
            }
        }
        writer
            .prepare_retirement(OsStr::new(&deleted_name(session)), DELETED)
            .and_then(|file| file.retire())
            .map_err(|_| deletion_error())
    }
}

impl SessionStore for WindowsSessionStore {
    fn list_sessions(&self, limit: usize) -> Result<Vec<SessionMetadata>, AgentError> {
        let writer = self.snapshots.writer()?;
        let mut names = self.names(&writer)?;
        names.sort_unstable();
        let mut items = Vec::new();
        for name in names {
            if items.len() == limit {
                break;
            }
            let Some(session) = session_from_leaf(&name, ".json") else {
                continue;
            };
            if self.deleted(&session)? {
                continue;
            }
            let entry = self.load_session(&session)?;
            items.push(SessionMetadata {
                session,
                logical_revision: entry.logical_revision(),
            });
        }
        Ok(items)
    }

    fn load_session(&self, session: &SessionId) -> Result<SessionCheckpoint, AgentError> {
        self.require_live(session)?;
        self.snapshots
            .load(session)?
            .map(|entry| entry.checkpoint)
            .ok_or_else(|| store_error("session was not found"))
    }

    fn save_checkpoint(&mut self, _: &SessionCheckpoint) -> Result<(), AgentError> {
        Err(store_error(
            "Windows session checkpoints are immutable; use the source journal",
        ))
    }

    fn initialize_session(&mut self, checkpoint: &SessionCheckpoint) -> Result<bool, AgentError> {
        let session = checkpoint.session();
        self.require_live(session)?;
        if self.snapshots.load(session)?.is_some() {
            return Ok(false);
        }
        if self.list_sessions(MAX_SESSIONS)?.len() >= MAX_SESSIONS {
            return Err(capacity_error(
                "Windows session limit reached; delete an old session",
            ));
        }
        self.snapshots.initialize(checkpoint, &[])?;
        Ok(true)
    }

    fn record_intent(&mut self, _: &ToolIntentRecord) -> Result<(), AgentError> {
        Err(store_error(
            "Windows tool intent requires its session identity",
        ))
    }

    fn record_outcome(&mut self, _: &ToolOutcomeRecord) -> Result<(), AgentError> {
        Err(store_error(
            "Windows tool outcome requires its session identity",
        ))
    }

    fn record_session_intent(
        &mut self,
        session: &SessionId,
        intent: &ToolIntentRecord,
    ) -> Result<(), AgentError> {
        self.require_live(session)?;
        self.snapshots.record_intent(session, intent)
    }

    fn record_session_outcome(
        &mut self,
        session: &SessionId,
        outcome: &ToolOutcomeRecord,
    ) -> Result<(), AgentError> {
        self.require_live(session)?;
        // Policy refusals and user denials may finish without a dispatch
        // intent. Those belong to source history, not the operation log.
        if outcome.effect == EffectState::NotStarted {
            let operations = self
                .snapshots
                .recover_operations(session)?
                .ok_or_else(|| store_error("session was not found"))?;
            if !operations.has_incomplete_tail()
                && !operations
                    .calls()
                    .iter()
                    .any(|call| call.run == outcome.run && call.call == outcome.call)
            {
                return Ok(());
            }
        }
        self.snapshots.record_outcome(session, outcome)
    }

    fn append_source_record(&mut self, record: &SourceRecord) -> Result<(), AgentError> {
        self.require_live(record.session())?;
        self.snapshots
            .append_sources(record.session(), std::slice::from_ref(record))
    }

    fn append_source_items(
        &mut self,
        session: &SessionId,
        run: &RunId,
        items: &[ModelContextItem],
    ) -> Result<u64, AgentError> {
        let history = self.history(session, true)?;
        let base = history.source_records.len();
        if items.is_empty() {
            return Ok(base as u64);
        }
        if items.len() > super::MAX_SOURCE_RECORDS.saturating_sub(base) {
            return Err(capacity_error("Windows session source history is full"));
        }
        let records = items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                SourceRecord::new(
                    session.clone(),
                    (base + index + 1) as u64,
                    run.clone(),
                    item.clone(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.snapshots.append_sources(session, &records)?;
        Ok((base + records.len()) as u64)
    }

    fn load_source_records(
        &self,
        session: &SessionId,
        after: u64,
        limit: usize,
    ) -> Result<Vec<SourceRecord>, AgentError> {
        Ok(self
            .history(session, false)?
            .source_records
            .into_iter()
            .filter(|record| record.sequence() > after)
            .take(limit)
            .collect())
    }

    fn last_source_sequence(&self, session: &SessionId) -> Result<u64, AgentError> {
        Ok(self.history(session, false)?.source_records.len() as u64)
    }

    fn delete_session(&mut self, session: &SessionId) -> Result<(), AgentError> {
        let mut writer = self.snapshots.writer()?;
        if !self.deleted(session)? {
            self.load_session(session)?;
            writer
                .create_new(OsStr::new(&deleted_name(session)), DELETED)
                .map_err(|_| deletion_error())?;
        }
        self.finish_deletion(&writer, session)
    }
}

fn deleted_name(session: &SessionId) -> String {
    format!("{}.deleted", snapshot_stem(session))
}

fn session_from_leaf(name: &str, suffix: &str) -> Option<SessionId> {
    let encoded = name.strip_prefix("initial-")?.strip_suffix(suffix)?;
    if !encoded.is_ascii() || encoded.len() % 2 != 0 {
        return None;
    }
    let bytes: Vec<u8> = (0..encoded.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&encoded[index..index + 2], 16).ok())
        .collect::<Option<_>>()?;
    let id = SessionId::new(String::from_utf8(bytes).ok()?).ok()?;
    (snapshot_stem(&id) == format!("initial-{encoded}")).then_some(id)
}

fn deletion_error() -> AgentError {
    store_error("Windows session deletion could not be confirmed; reopen the workspace")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows_snapshots::tests::{Fixture, checkpoint};
    use nxa_core::{
        ApprovedScope, CallId, Evidence, ExecutionStatus, M0_REVISION, NormalizedArgs, ToolId,
    };
    use nxa_windows::ntfs::PrivateDirectory;

    fn open(fixture: &Fixture) -> Result<WindowsSessionStore, Box<dyn std::error::Error>> {
        let lease = PrivateDirectory::open_or_create(&fixture.0, OsStr::new("owner"))?.lease()?;
        Ok(WindowsSessionStore::open(fixture.store()?, lease)?)
    }

    #[test]
    fn desktop_selection_is_private_to_its_store_and_survives_reopen()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Fixture::new()?;
        let other = Fixture::new()?;
        let store = open(&fixture)?;
        let selected = store.desktop_selection()?;
        assert!(selected.load()?.is_none());
        let one = SessionId::new("session-one")?;
        let two = SessionId::new("session-two")?;
        selected.save(Some(&one))?;
        selected.save(Some(&two))?;
        selected.save(Some(&one))?;
        drop(selected);
        drop(store);
        let store = open(&fixture)?;
        let selected = store.desktop_selection()?;
        assert_eq!(selected.load()?, Some(one));
        let unrelated = open(&other)?;
        assert!(unrelated.desktop_selection()?.load()?.is_none());
        selected.save(None)?;
        drop(selected);
        drop(store);
        assert!(open(&fixture)?.desktop_selection()?.load()?.is_none());
        Ok(())
    }

    #[test]
    fn runtime_store_reopens_source_batches_and_refuses_parallel_owner()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Fixture::new()?;
        let mut store = open(&fixture)?;
        assert!(open(&fixture).is_err());
        let checkpoint = checkpoint("session-a", 1);
        let id = checkpoint.session();
        let run = RunId::new("synthetic-run")?;
        assert!(store.initialize_session(&checkpoint)?);
        assert!(!store.initialize_session(&checkpoint)?);
        let items = [
            ModelContextItem::user_text("synthetic first")?,
            ModelContextItem::user_text("synthetic second")?,
        ];
        assert_eq!(store.append_source_items(id, &run, &items)?, 2);
        let mut outcome = ToolOutcomeRecord {
            run,
            call: CallId::new("fixture-call")?,
            status: ExecutionStatus::Denied,
            effect: EffectState::NotStarted,
            evidence: Evidence::HostObserved,
            truncated: false,
        };
        store.record_session_outcome(id, &outcome)?;
        outcome.status = ExecutionStatus::Failed;
        outcome.effect = EffectState::Unknown;
        assert!(store.record_session_outcome(id, &outcome).is_err());
        store.record_session_intent(
            id,
            &ToolIntentRecord {
                run: outcome.run.clone(),
                call: outcome.call.clone(),
                tool: ToolId::new("host_write", M0_REVISION)?,
                args: NormalizedArgs::new(r#"{"path":"synthetic.txt"}"#)?,
                scope: ApprovedScope::new("synthetic-old-approval")?,
            },
        )?;
        drop(store);
        let store = open(&fixture)?;
        assert_eq!(store.list_sessions(64)?[0].session, *id);
        assert_eq!(
            crate::recover_session(&store, id)?.source_records().len(),
            2
        );
        assert_eq!(store.load_source_records(id, 1, 1)?[0].item(), &items[1]);
        let evidence = store.snapshots.recover_operations(id)?.unwrap();
        assert_eq!(evidence.calls().len(), 1);
        assert!(evidence.calls()[0].outcome.is_none());
        Ok(())
    }

    #[test]
    fn interrupted_delete_is_invisible_and_completed_on_reopen()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Fixture::new()?;
        let mut store = open(&fixture)?;
        let checkpoint = checkpoint("delete-me", 1);
        let keep = self::checkpoint("keep-me", 1);
        let id = checkpoint.session();
        store.initialize_session(&checkpoint)?;
        store.initialize_session(&keep)?;
        store.append_source_items(
            id,
            &RunId::new("synthetic-run")?,
            &[ModelContextItem::user_text("synthetic")?],
        )?;
        store
            .snapshots
            .writer()?
            .create_new(OsStr::new(&deleted_name(id)), DELETED)?;
        assert!(store.load_session(id).is_err());
        assert_eq!(store.list_sessions(64)?.len(), 1);
        drop(store);
        let mut store = open(&fixture)?;
        assert!(store.snapshots.recover(id)?.is_none());
        assert!(!store.deleted(id)?);
        store.delete_session(keep.session())?;
        assert!(store.list_sessions(64)?.is_empty());
        Ok(())
    }
}
