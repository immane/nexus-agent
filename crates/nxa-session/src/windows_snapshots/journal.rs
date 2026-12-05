//! Bounded source-only journal for an immutable Windows session snapshot.

use std::ffi::OsStr;

use nxa_core::{AgentError, SessionId, SourceRecord};

use super::{
    MAX_SOURCE_RECORDS, MAX_STORE_BYTES, RecoveredSession, WindowsSessionSnapshots, capacity_error,
    decode_snapshot, snapshot_stem, source_record_value, store_error,
};
use crate::{
    OPERATIONS_FORMAT_REVISION, SnapshotBudget, check_keys, field, number, parse_source_record,
    value_nodes,
};

/// Inert checkpoint and source history. A partial final JSONL line is
/// surfaced separately; it is never exposed as accepted history.
#[derive(Debug)]
pub struct WindowsSessionRecovery {
    history: RecoveredSession,
    incomplete_tail: bool,
}

impl WindowsSessionRecovery {
    pub fn history(&self) -> &RecoveredSession {
        &self.history
    }

    pub(super) fn into_history(self) -> RecoveredSession {
        self.history
    }

    pub fn has_incomplete_tail(&self) -> bool {
        self.incomplete_tail
    }
}

impl WindowsSessionSnapshots {
    /// Load the selected snapshot and its complete source batches. There is
    /// no scan, truncation, operation replay, or authorization revival.
    pub fn recover(
        &self,
        session: &SessionId,
    ) -> Result<Option<WindowsSessionRecovery>, AgentError> {
        let Some(initial) = self.read_snapshot(session)? else {
            if self.read_journal(session)?.is_some() {
                return Err(store_error(
                    "Windows session source journal has no initial snapshot",
                ));
            }
            if self.read_operation_journal(session)?.is_some() {
                return Err(store_error(
                    "Windows operation journal has no initial snapshot",
                ));
            }
            return Ok(None);
        };
        let journal = self.read_journal(session)?;
        let (history, _, incomplete_tail) =
            merge(session, &initial, journal.as_deref().unwrap_or_default())?;
        Ok(Some(WindowsSessionRecovery {
            history,
            incomplete_tail,
        }))
    }

    /// Append one source batch with sequences continuing after the snapshot
    /// and prior journal records. An incomplete tail blocks further writes.
    /// This is not a crash-durable acknowledgement; if publication fails,
    /// explicitly recover to reconcile before deciding whether to retry.
    pub fn append_sources(
        &self,
        session: &SessionId,
        sources: &[SourceRecord],
    ) -> Result<(), AgentError> {
        let mut writer = self.writer()?;
        let initial = self
            .read_snapshot(session)?
            .ok_or_else(|| store_error("Windows session source journal has no initial snapshot"))?;
        let journal = self.read_journal(session)?;
        let journal_bytes = journal.as_deref().unwrap_or_default();
        let (mut history, mut budget, incomplete_tail) = merge(session, &initial, journal_bytes)?;
        if incomplete_tail {
            return Err(store_error(
                "Windows session source journal has an incomplete tail",
            ));
        }
        if sources.is_empty()
            || sources.len() > MAX_SOURCE_RECORDS.saturating_sub(history.source_records.len())
        {
            return Err(capacity_error(
                "Windows session source batch count is invalid",
            ));
        }
        let bytes = encode_batch(sources)?;
        if bytes.len() > MAX_STORE_BYTES.saturating_sub(journal_bytes.len()) {
            return Err(capacity_error(
                "Windows session source journal exceeds its byte limit",
            ));
        }
        // Validate the exact line under the same rules used when reopening.
        merge_line(
            session,
            &mut history.source_records,
            &mut budget,
            &bytes[..bytes.len() - 1],
        )?;
        let name = journal_name(session);
        let leaf = OsStr::new(&name);
        let written = match journal {
            Some(existing) => writer.append_existing(leaf, &existing, &bytes, MAX_STORE_BYTES),
            None => writer.create_new(leaf, &bytes),
        };
        written.map_err(|_| store_error("Windows session source append failed; reopen required"))
    }

    pub(super) fn read_journal(&self, session: &SessionId) -> Result<Option<Vec<u8>>, AgentError> {
        self.directory
            .read(OsStr::new(&journal_name(session)), MAX_STORE_BYTES)
            .map_err(|_| store_error("private Windows session source journal could not be read"))
    }
}

pub(super) fn journal_name(session: &SessionId) -> String {
    format!("{}.sources.jsonl", snapshot_stem(session))
}

fn encode_batch(records: &[SourceRecord]) -> Result<Vec<u8>, AgentError> {
    let mut remaining = MAX_STORE_BYTES;
    let mut values = Vec::with_capacity(records.len());
    for record in records {
        let value = source_record_value(record);
        let size = serde_json::to_vec(&value)
            .map_err(|_| store_error("Windows session source batch could not be encoded"))?
            .len();
        remaining = remaining
            .checked_sub(size)
            .ok_or_else(|| capacity_error("Windows session source batch exceeds its byte limit"))?;
        values.push(value);
    }
    let mut bytes = serde_json::to_vec(&serde_json::json!({
        "revision": OPERATIONS_FORMAT_REVISION, "kind": "source_batch", "record": values,
    }))
    .map_err(|_| store_error("Windows session source batch could not be encoded"))?;
    bytes.push(b'\n');
    if bytes.len() > MAX_STORE_BYTES {
        return Err(capacity_error(
            "Windows session source batch exceeds its byte limit",
        ));
    }
    Ok(bytes)
}

fn merge(
    session: &SessionId,
    initial: &[u8],
    journal: &[u8],
) -> Result<(RecoveredSession, SnapshotBudget, bool), AgentError> {
    let mut history = decode_snapshot(session, initial)?;
    let mut budget = SnapshotBudget::from_bytes(initial)?;
    let end = journal
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |index| index + 1);
    for line in journal[..end].split_inclusive(|byte| *byte == b'\n') {
        merge_line(
            session,
            &mut history.source_records,
            &mut budget,
            &line[..line.len() - 1],
        )?;
    }
    Ok((history, budget, end != journal.len()))
}

fn merge_line(
    session: &SessionId,
    sources: &mut Vec<SourceRecord>,
    budget: &mut SnapshotBudget,
    line: &[u8],
) -> Result<(), AgentError> {
    let invalid =
        || store_error("Windows session source journal contains an invalid complete line");
    let text = std::str::from_utf8(line).map_err(|_| invalid())?;
    let value =
        nxa_validation::parse_document_object(text, MAX_STORE_BYTES).map_err(|_| invalid())?;
    check_keys(&value, &["revision", "kind", "record"])?;
    if number(field(&value, "revision")?)? != OPERATIONS_FORMAT_REVISION
        || field(&value, "kind")?.as_str() != Some("source_batch")
    {
        return Err(invalid());
    }
    let records = field(&value, "record")?.as_array().ok_or_else(invalid)?;
    if records.is_empty() || records.len() > MAX_SOURCE_RECORDS.saturating_sub(sources.len()) {
        return Err(capacity_error(
            "Windows session source batch count is invalid",
        ));
    }
    // A full encoded line (with its envelope) is a conservative upper
    // bound on the added JSON bytes in a merged snapshot.
    budget.bytes = budget.bytes.saturating_add(line.len() + 1);
    for record in records {
        budget.nodes = budget.nodes.saturating_add(value_nodes(record));
    }
    budget.check(0)?;
    for value in records {
        let record = parse_source_record(value)?;
        if record.session() != session || record.sequence() != sources.len() as u64 + 1 {
            return Err(store_error(
                "Windows session source journal sequence is invalid",
            ));
        }
        sources.push(record);
    }
    Ok(())
}
