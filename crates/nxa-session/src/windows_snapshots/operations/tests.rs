use std::fs;
use std::io;
use std::path::PathBuf;

use nxa_core::{
    ApprovedScope, EffectState, ErrorCategory, Evidence, ExecutionStatus, M0_REVISION,
    NormalizedArgs,
};

use super::super::tests::{Fixture, checkpoint};
use super::*;

fn intent(call: &str) -> ToolIntentRecord {
    ToolIntentRecord {
        run: RunId::new("fixture-run").unwrap(),
        call: CallId::new(call).unwrap(),
        tool: ToolId::new("host_write", M0_REVISION).unwrap(),
        args: NormalizedArgs::new(r#"{"path":"synthetic-private-argument"}"#).unwrap(),
        scope: ApprovedScope::new("synthetic-old-approval").unwrap(),
    }
}

fn outcome(intent: &ToolIntentRecord) -> ToolOutcomeRecord {
    ToolOutcomeRecord {
        run: intent.run.clone(),
        call: intent.call.clone(),
        status: ExecutionStatus::Failed,
        effect: EffectState::Unknown,
        evidence: Evidence::Uncertain,
        truncated: true,
    }
}

fn log_path(fixture: &Fixture, session: &SessionId) -> PathBuf {
    fixture.0.join("sessions").join(operation_name(session))
}

fn write_fixture(
    store: &WindowsSessionSnapshots,
    session: &SessionId,
    data: &[u8],
) -> io::Result<()> {
    store
        .directory
        .try_writer()?
        .create_new(OsStr::new(&operation_name(session)), data)
}

#[test]
fn reopening_preserves_effect_evidence_without_old_approval_or_arguments()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let snapshot = checkpoint("ops", 1);
    let id = snapshot.session();
    store.initialize(&snapshot, &[])?;
    let confirmed = intent("completed");
    let pending = intent("pending");
    let observed = outcome(&confirmed);
    store.record_intent(id, &confirmed)?;
    store.record_intent(id, &pending)?;
    store.record_outcome(id, &observed)?;
    let original = fs::read(log_path(&fixture, id))?;
    store.record_intent(id, &confirmed)?;
    store.record_outcome(id, &observed)?;
    assert_eq!(fs::read(log_path(&fixture, id))?, original);
    drop(store);

    let reopened = fixture.store()?;
    let recovery = reopened.recover_operations(id)?.unwrap();
    assert!(!recovery.has_incomplete_tail());
    let [first, second] = recovery.calls() else {
        panic!("expected two recorded calls");
    };
    assert_eq!(first.call, confirmed.call);
    assert_eq!(first.outcome.as_ref(), Some(&observed));
    assert_eq!(second.call, pending.call);
    assert!(
        second.outcome.is_none(),
        "unconfirmed effect must remain unknown"
    );
    let displayed = format!("{recovery:?}");
    assert!(!displayed.contains("synthetic-old-approval"));
    assert!(!displayed.contains("synthetic-private-argument"));
    assert!(
        reopened
            .recover(id)?
            .unwrap()
            .history()
            .source_records()
            .is_empty()
    );
    Ok(())
}

#[test]
fn unmatched_or_conflicting_records_and_busy_writer_leave_journal_unchanged()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let snapshot = checkpoint("conflict", 1);
    let id = snapshot.session();
    store.initialize(&snapshot, &[])?;
    let recorded = intent("first");
    let actual = outcome(&recorded);
    assert!(store.record_outcome(id, &actual).is_err());
    assert!(!log_path(&fixture, id).exists());
    let writer = store.directory.try_writer()?;
    assert!(store.record_intent(id, &recorded).is_err());
    drop(writer);
    store.record_intent(id, &recorded)?;
    let before = fs::read(log_path(&fixture, id))?;
    let mut inconsistent = actual.clone();
    inconsistent.status = ExecutionStatus::Denied;
    assert!(store.record_outcome(id, &inconsistent).is_err());
    let mut conflicting = recorded.clone();
    conflicting.scope = ApprovedScope::new("different-history")?;
    assert!(store.record_intent(id, &conflicting).is_err());
    assert_eq!(fs::read(log_path(&fixture, id))?, before);
    store.record_outcome(id, &actual)?;
    let after = fs::read(log_path(&fixture, id))?;
    let mut different = actual.clone();
    different.truncated = false;
    assert!(store.record_outcome(id, &different).is_err());
    assert_eq!(fs::read(log_path(&fixture, id))?, after);
    Ok(())
}

#[test]
fn incomplete_outcome_is_not_observed_and_blocks_further_writes()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let snapshot = checkpoint("partial-outcome", 1);
    let id = snapshot.session();
    store.initialize(&snapshot, &[])?;
    let record = intent("pending");
    let outcome = outcome(&record);
    let mut data = encode_line(id, "intent", intent_value(&record))?;
    let mut partial = encode_line(id, "outcome", outcome_value(&outcome))?;
    assert_eq!(partial.pop(), Some(b'\n'));
    data.extend_from_slice(&partial);
    write_fixture(&store, id, &data)?;
    let recovered = store.recover_operations(id)?.unwrap();
    assert!(recovered.has_incomplete_tail());
    assert_eq!(recovered.calls().len(), 1);
    assert!(recovered.calls()[0].outcome.is_none());
    assert!(store.record_outcome(id, &outcome).is_err());
    assert_eq!(fs::read(log_path(&fixture, id))?, data);
    Ok(())
}

#[test]
fn orphan_corrupt_and_cross_session_operations_fail_closed()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let orphan = checkpoint("orphan-ops", 1);
    let wrong = checkpoint("wrong-ops", 1);
    let corrupt = checkpoint("corrupt-ops", 1);
    let out_of_order = checkpoint("unordered-ops", 1);
    let intent = intent("one");
    let row = encode_line(orphan.session(), "intent", intent_value(&intent))?;
    write_fixture(&store, orphan.session(), &row)?;
    assert!(store.recover_operations(orphan.session()).is_err());
    assert!(store.recover(orphan.session()).is_err());
    assert!(store.initialize(&orphan, &[]).is_err());
    store.initialize(&wrong, &[])?;
    write_fixture(&store, wrong.session(), &row)?;
    assert!(store.recover_operations(wrong.session()).is_err());
    store.initialize(&corrupt, &[])?;
    write_fixture(&store, corrupt.session(), b"{invalid}\npartial")?;
    assert!(store.recover_operations(corrupt.session()).is_err());
    store.initialize(&out_of_order, &[])?;
    let reversed = encode_line(
        out_of_order.session(),
        "outcome",
        outcome_value(&outcome(&intent)),
    )?;
    write_fixture(&store, out_of_order.session(), &reversed)?;
    assert!(store.recover_operations(out_of_order.session()).is_err());
    Ok(())
}

#[test]
fn pending_intent_reserves_its_outcome_byte_budget() -> Result<(), AgentError> {
    let mut state = OperationLog::default();
    let intent = intent("reserved");
    let actual = outcome(&intent);
    assert!(state.apply(Record::Intent(intent))?);
    let used = MAX_STORE_BYTES - MAX_OUTCOME_JOURNAL_LINE_BYTES;
    state.check_capacity(used)?;
    assert_eq!(
        state.check_capacity(used + 1).unwrap_err().category(),
        ErrorCategory::ResourceLimit,
    );
    assert!(state.apply(Record::Outcome(actual))?);
    state.check_capacity(MAX_STORE_BYTES)?;
    Ok(())
}
