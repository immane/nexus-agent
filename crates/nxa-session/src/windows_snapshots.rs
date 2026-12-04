//! Private, immutable initial snapshots for explicitly selected sessions.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use nxa_core::{AgentError, SessionCheckpoint, SessionId, SourceRecord};
use nxa_windows::app_data::{AppData, AppDataArea};
use nxa_windows::ntfs::PrivateDirectory;

use super::{
    MAX_SOURCE_RECORDS, MAX_STORE_BYTES, RecoveredSession, capacity_error, decode, encode,
    source_record_value, store_error,
};

mod journal;
mod operations;
mod selection;
mod store;
pub use journal::WindowsSessionRecovery;
pub use operations::{WindowsOperationRecovery, WindowsRecordedCall};
pub use selection::WindowsDesktopSelection;
pub use store::WindowsSessionStore;

/// Host-managed initial session snapshots in the private Windows sessions
/// area, with separate source and operation journals. This is not a runtime
/// `SessionStore`: it does not admit operations, index sessions, replace
/// snapshots, or acknowledge crash durability.
pub struct WindowsSessionSnapshots {
    directory: PrivateDirectory,
}

impl WindowsSessionSnapshots {
    /// Bind the managed sessions area outside the selected project. This
    /// does not read any session or fall back to ephemeral storage.
    pub fn open_for_project(project: &Path) -> Result<Self, AgentError> {
        let app = AppData::open_for_project(project)
            .map_err(|_| store_error("private Windows session location is unavailable"))?;
        let directory = app
            .open_area(AppDataArea::Sessions)
            .map_err(|_| store_error("private Windows sessions directory is unavailable"))?;
        Ok(Self { directory })
    }

    /// Publish one initial checkpoint and its ordered source records.
    /// A duplicate session ID is refused without changing its snapshot.
    pub fn initialize(
        &self,
        checkpoint: &SessionCheckpoint,
        sources: &[SourceRecord],
    ) -> Result<(), AgentError> {
        let session = checkpoint.session();
        check_sources(session, sources)?;
        // Reject over-budget source sets incrementally before building a
        // full snapshot value. The shared encoder still checks total bytes.
        let mut remaining =
            checkpoint
                .messages()
                .iter()
                .try_fold(MAX_STORE_BYTES, |remaining, message| {
                    remaining
                        .checked_sub(message.text.len())
                        .ok_or_else(|| capacity_error("session store size limit is exceeded"))
                })?;
        for source in sources {
            let size = serde_json::to_vec(&source_record_value(source))
                .map_err(|_| store_error("session store could not be encoded"))?
                .len();
            remaining = remaining
                .checked_sub(size)
                .ok_or_else(|| capacity_error("session store size limit is exceeded"))?;
        }
        let bytes = encode(std::slice::from_ref(checkpoint), &[], &[], sources)?;
        // The strict decoder also checks parser limits, including node count.
        decode_snapshot(session, &bytes)?;
        let mut writer = self.writer()?;
        if self.read_journal(session)?.is_some() || self.read_operation_journal(session)?.is_some()
        {
            return Err(store_error("Windows session already has a journal"));
        }
        let leaf = snapshot_name(session);
        writer
            .create_new(OsStr::new(&leaf), &bytes)
            .map_err(|error| match error.kind() {
                io::ErrorKind::AlreadyExists => {
                    store_error("Windows session snapshot already exists")
                }
                _ => store_error("private Windows session snapshot could not be written"),
            })
    }

    /// Read only the requested initial snapshot, without the source journal.
    /// Use [`Self::recover`] for merged history. `None` means the snapshot is
    /// missing; unsupported or unsafe data is reported as an error.
    pub fn load(&self, session: &SessionId) -> Result<Option<RecoveredSession>, AgentError> {
        self.read_snapshot(session)?
            .map(|bytes| decode_snapshot(session, &bytes))
            .transpose()
    }

    fn read_snapshot(&self, session: &SessionId) -> Result<Option<Vec<u8>>, AgentError> {
        let leaf = snapshot_name(session);
        self.directory
            .read(OsStr::new(&leaf), MAX_STORE_BYTES)
            .map_err(|_| store_error("private Windows session snapshot could not be read"))
    }

    fn writer(&self) -> Result<nxa_windows::ntfs::PrivateWriter<'_>, AgentError> {
        self.directory
            .try_writer()
            .map_err(|error| match error.kind() {
                io::ErrorKind::WouldBlock => store_error("private Windows session writer is busy"),
                _ => store_error("private Windows session writer is unavailable"),
            })
    }
}

fn snapshot_name(session: &SessionId) -> String {
    format!("{}.json", snapshot_stem(session))
}

fn snapshot_stem(session: &SessionId) -> String {
    // Lowercase hex preserves case-sensitive IDs on a case-folding
    // filesystem. Keep this initial-only namespace distinct from Unix
    // snapshots and their mutable operation journals.
    let encoded: String = session
        .as_str()
        .bytes()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("initial-{encoded}")
}

fn check_sources(session: &SessionId, sources: &[SourceRecord]) -> Result<(), AgentError> {
    if sources.len() > MAX_SOURCE_RECORDS {
        return Err(capacity_error("session source history exceeds its bound"));
    }
    if sources.iter().enumerate().any(|(index, record)| {
        record.session() != session || record.sequence() != (index + 1) as u64
    }) {
        return Err(store_error("session source history is invalid"));
    }
    Ok(())
}

fn decode_snapshot(session: &SessionId, bytes: &[u8]) -> Result<RecoveredSession, AgentError> {
    let (mut checkpoints, intents, outcomes, source_records) = decode(bytes)?;
    if !intents.is_empty() || !outcomes.is_empty() {
        return Err(store_error(
            "initial session snapshot contains operation records",
        ));
    }
    if checkpoints.len() != 1 {
        return Err(store_error(
            "initial session snapshot must contain one checkpoint",
        ));
    }
    let checkpoint = checkpoints.pop().expect("one checkpoint");
    if checkpoint.session() != session {
        return Err(store_error(
            "loaded session identity does not match request",
        ));
    }
    check_sources(session, &source_records)?;
    Ok(RecoveredSession {
        checkpoint,
        source_records,
    })
}

#[cfg(test)]
mod tests;
