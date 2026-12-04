//! Private operation evidence, separate from source history and run admission.

use std::collections::HashMap;
use std::ffi::OsStr;

use nxa_core::{
    AgentError, CallId, RunId, SessionId, ToolId, ToolIntentRecord, ToolOutcomeRecord,
    store::{MAX_INTENT_RECORDS, MAX_OUTCOME_RECORDS},
};
use serde_json::{Value, json};

use super::{MAX_STORE_BYTES, WindowsSessionSnapshots, capacity_error, snapshot_stem, store_error};
use crate::{
    MAX_OUTCOME_JOURNAL_LINE_BYTES, OPERATIONS_FORMAT_REVISION, check_keys, field, intent_value,
    number, outcome_value, parse_intent, parse_outcome,
};

/// Historical evidence for a call, without its arguments or approval scope.
#[derive(Debug)]
pub struct WindowsRecordedCall {
    pub run: RunId,
    pub call: CallId,
    pub tool: ToolId,
    /// A missing outcome means the effect is unconfirmed, not that the
    /// operation was never dispatched or can safely be retried.
    pub outcome: Option<ToolOutcomeRecord>,
}

/// Complete observed records from one selected session's operation journal.
#[derive(Debug)]
pub struct WindowsOperationRecovery {
    calls: Vec<WindowsRecordedCall>,
    incomplete_tail: bool,
}

impl WindowsOperationRecovery {
    /// Records in first-intent order. Recovery confers no execution authority.
    pub fn calls(&self) -> &[WindowsRecordedCall] {
        &self.calls
    }

    pub fn has_incomplete_tail(&self) -> bool {
        self.incomplete_tail
    }
}

impl WindowsSessionSnapshots {
    /// Record intent evidence, not an authorization or a crash-durable receipt.
    /// Re-recording an identical intent leaves the journal unchanged.
    pub fn record_intent(
        &self,
        session: &SessionId,
        intent: &ToolIntentRecord,
    ) -> Result<(), AgentError> {
        self.record_operation(session, "intent", intent_value(intent))
    }

    /// Record an outcome for an existing intent in the selected session.
    /// If writing fails, reconcile from history before deciding whether to retry.
    pub fn record_outcome(
        &self,
        session: &SessionId,
        outcome: &ToolOutcomeRecord,
    ) -> Result<(), AgentError> {
        self.record_operation(session, "outcome", outcome_value(outcome))
    }

    /// Read evidence for the selected session without replay, grants, or
    /// journal repair. A trailing incomplete record is never accepted.
    pub fn recover_operations(
        &self,
        session: &SessionId,
    ) -> Result<Option<WindowsOperationRecovery>, AgentError> {
        let initial = self.load(session)?;
        let journal = self.read_operation_journal(session)?;
        if initial.is_none() {
            if journal.is_some() {
                return Err(no_initial());
            }
            return Ok(None);
        }
        let state = OperationLog::decode(session, journal.as_deref().unwrap_or_default())?;
        Ok(Some(WindowsOperationRecovery {
            incomplete_tail: state.incomplete_tail,
            calls: state
                .calls
                .into_iter()
                .map(|call| WindowsRecordedCall {
                    run: call.intent.run,
                    call: call.intent.call,
                    tool: call.intent.tool,
                    outcome: call.outcome,
                })
                .collect(),
        }))
    }

    fn record_operation(
        &self,
        session: &SessionId,
        kind: &str,
        value: Value,
    ) -> Result<(), AgentError> {
        let mut writer = self.writer()?;
        self.load(session)?.ok_or_else(no_initial)?;
        let journal = self.read_operation_journal(session)?;
        let existing = journal.as_deref().unwrap_or_default();
        let mut state = OperationLog::decode(session, existing)?;
        if state.incomplete_tail {
            return Err(store_error(
                "Windows operation journal has an incomplete tail",
            ));
        }

        let bytes = encode_line(session, kind, value)?;
        let record = decode_line(session, &bytes)?;
        if !state.apply(record)? {
            return Ok(());
        }
        state.check_capacity(existing.len().saturating_add(bytes.len()))?;
        let filename = operation_name(session);
        let leaf = OsStr::new(&filename);
        match journal {
            Some(existing) => writer.append_existing(leaf, &existing, &bytes, MAX_STORE_BYTES),
            None => writer.create_new(leaf, &bytes),
        }
        .map_err(|_| store_error("Windows operation journal write failed; reopen required"))
    }

    pub(super) fn read_operation_journal(
        &self,
        session: &SessionId,
    ) -> Result<Option<Vec<u8>>, AgentError> {
        self.directory
            .read(OsStr::new(&operation_name(session)), MAX_STORE_BYTES)
            .map_err(|_| store_error("private Windows operation journal could not be read"))
    }
}

fn no_initial() -> AgentError {
    store_error("Windows operation journal has no initial snapshot")
}

pub(super) fn operation_name(session: &SessionId) -> String {
    format!("{}.operations.jsonl", snapshot_stem(session))
}

fn encode_line(session: &SessionId, kind: &str, record: Value) -> Result<Vec<u8>, AgentError> {
    let mut bytes = serde_json::to_vec(&json!({
        "revision": OPERATIONS_FORMAT_REVISION,
        "session": session.as_str(),
        "kind": kind,
        "record": record,
    }))
    .map_err(|_| store_error("Windows operation journal record could not be encoded"))?;
    bytes.push(b'\n');
    Ok(bytes)
}

enum Record {
    Intent(ToolIntentRecord),
    Outcome(ToolOutcomeRecord),
}

fn decode_line(session: &SessionId, line: &[u8]) -> Result<Record, AgentError> {
    let invalid = || store_error("Windows operation journal contains an invalid complete line");
    let text = std::str::from_utf8(line.strip_suffix(b"\n").ok_or_else(invalid)?)
        .map_err(|_| invalid())?;
    let value =
        nxa_validation::parse_document_object(text, MAX_STORE_BYTES).map_err(|_| invalid())?;
    check_keys(&value, &["revision", "session", "kind", "record"])?;
    if number(field(&value, "revision")?)? != OPERATIONS_FORMAT_REVISION
        || field(&value, "session")?.as_str() != Some(session.as_str())
    {
        return Err(invalid());
    }
    let record = field(&value, "record")?;
    match field(&value, "kind")?.as_str() {
        Some("intent") => parse_intent(record).map(Record::Intent),
        Some("outcome") if line.len() <= MAX_OUTCOME_JOURNAL_LINE_BYTES => {
            parse_outcome(record).map(Record::Outcome)
        }
        _ => Err(invalid()),
    }
}

struct LoggedCall {
    intent: ToolIntentRecord,
    outcome: Option<ToolOutcomeRecord>,
}

#[derive(Default)]
struct OperationLog {
    calls: Vec<LoggedCall>,
    by_key: HashMap<(RunId, CallId), usize>,
    pending: usize,
    incomplete_tail: bool,
}

impl OperationLog {
    fn decode(session: &SessionId, bytes: &[u8]) -> Result<Self, AgentError> {
        let mut state = Self::default();
        let mut complete = 0;
        for line in bytes.split_inclusive(|byte| *byte == b'\n') {
            if !line.ends_with(b"\n") {
                state.incomplete_tail = true;
                break;
            }
            state.apply(decode_line(session, line)?)?;
            complete += line.len();
            state.check_capacity(complete)?;
        }
        Ok(state)
    }

    fn check_capacity(&self, used: usize) -> Result<(), AgentError> {
        // Keep enough space for a bounded outcome for every recorded but
        // unconfirmed intent, including across later appends.
        if self.calls.len() > MAX_OUTCOME_RECORDS
            || used.saturating_add(self.pending.saturating_mul(MAX_OUTCOME_JOURNAL_LINE_BYTES))
                > MAX_STORE_BYTES
        {
            return Err(capacity_error(
                "Windows operation journal capacity is exhausted",
            ));
        }
        Ok(())
    }

    /// `false` means an identical record was previously accepted.
    fn apply(&mut self, record: Record) -> Result<bool, AgentError> {
        match record {
            Record::Intent(intent) => {
                let key = (intent.run.clone(), intent.call.clone());
                if let Some(index) = self.by_key.get(&key) {
                    return if self.calls[*index].intent == intent {
                        Ok(false)
                    } else {
                        Err(store_error(
                            "Windows operation intent conflicts with an existing record",
                        ))
                    };
                }
                if self.calls.len() >= MAX_INTENT_RECORDS {
                    return Err(capacity_error(
                        "Windows operation history exceeds its record limit",
                    ));
                }
                self.by_key.insert(key, self.calls.len());
                self.calls.push(LoggedCall {
                    intent,
                    outcome: None,
                });
                self.pending += 1;
            }
            Record::Outcome(outcome) => {
                let key = (outcome.run.clone(), outcome.call.clone());
                let index = self.by_key.get(&key).ok_or_else(|| {
                    store_error("Windows operation outcome has no matching intent")
                })?;
                let call = &mut self.calls[*index];
                if let Some(previous) = &call.outcome {
                    return if previous == &outcome {
                        Ok(false)
                    } else {
                        Err(store_error(
                            "Windows operation outcome conflicts with an existing record",
                        ))
                    };
                }
                call.outcome = Some(outcome);
                self.pending -= 1;
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
