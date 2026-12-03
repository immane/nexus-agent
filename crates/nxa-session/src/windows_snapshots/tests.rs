use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use nxa_core::store::StoredMessage;
use nxa_core::{
    ApprovedScope, CallId, ErrorCategory, M0_REVISION, ModelContextItem, NormalizedArgs, RunId,
    STORE_FORMAT_REVISION, ToolCall, ToolId, ToolIntentRecord, TurnId,
};

use super::*;

static NEXT: AtomicU64 = AtomicU64::new(0);

pub(super) struct Fixture(pub(super) PathBuf);

impl Fixture {
    pub(super) fn new() -> io::Result<Self> {
        for _ in 0..32 {
            let path = std::env::temp_dir().join(format!(
                "nxa-win-sessions-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    pub(super) fn store(&self) -> io::Result<WindowsSessionSnapshots> {
        Ok(WindowsSessionSnapshots {
            directory: PrivateDirectory::open_or_create(&self.0, OsStr::new("sessions"))?,
        })
    }

    fn snapshot(&self, session: &SessionId) -> PathBuf {
        self.0.join("sessions").join(snapshot_name(session))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("Windows session fixture cleanup failed: {error}");
        }
    }
}

pub(super) fn checkpoint(id: &str, logical_revision: u64) -> SessionCheckpoint {
    SessionCheckpoint::new(
        SessionId::new(id).unwrap(),
        STORE_FORMAT_REVISION,
        logical_revision,
        vec![StoredMessage {
            source: "user".to_owned(),
            text: "synthetic history".to_owned(),
            complete: true,
        }],
        "fixture-profile",
    )
    .unwrap()
}

fn record(session: &SessionId, sequence: u64, item: ModelContextItem) -> SourceRecord {
    SourceRecord::new(
        session.clone(),
        sequence,
        RunId::new("historical-run").unwrap(),
        item,
    )
    .unwrap()
}

fn write_fixture(
    store: &WindowsSessionSnapshots,
    session: &SessionId,
    bytes: &[u8],
) -> io::Result<()> {
    store
        .directory
        .try_writer()?
        .create_new(OsStr::new(&snapshot_name(session)), bytes)
}

#[test]
fn initial_snapshot_reopens_with_ordered_inert_history_without_replacement()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let first = fixture.store()?;
    let saved = checkpoint("Session-A", 1);
    let id = saved.session();
    assert!(first.load(id)?.is_none());
    let call = ToolCall::new(
        RunId::new("historical-run").unwrap(),
        TurnId::new("historical-turn").unwrap(),
        CallId::new("historical-call").unwrap(),
        ToolId::new("host_write", M0_REVISION).unwrap(),
        NormalizedArgs::new(r#"{"path":"synthetic-history-only.txt","content":"never applied"}"#)
            .unwrap(),
    );
    let sources = [
        record(id, 1, ModelContextItem::user_text("synthetic history")?),
        record(
            id,
            2,
            ModelContextItem::assistant_call_with_reasoning(
                "item-call",
                "provider-call",
                call,
                None,
            )?,
        ),
    ];
    first.initialize(&saved, &sources)?;
    // A case-distinct SessionId has its own NTFS filename and history.
    let lower = checkpoint("session-a", 2);
    first.initialize(&lower, &[])?;
    drop(first);

    let reopened = fixture.store()?;
    let error = reopened
        .initialize(&checkpoint("Session-A", 9), &[])
        .unwrap_err();
    assert_eq!(error.message(), "Windows session snapshot already exists");
    let recovered = reopened.load(id)?.expect("selected snapshot");
    assert_eq!(recovered.checkpoint(), &saved);
    assert_eq!(recovered.source_records(), &sources);
    assert_eq!(
        reopened.load(lower.session())?.unwrap().checkpoint(),
        &lower
    );
    let (checkpoints, intents, outcomes, records) = decode(&fs::read(fixture.snapshot(id))?)?;
    assert_eq!(checkpoints, [saved]);
    assert_eq!(records, sources);
    assert!(intents.is_empty() && outcomes.is_empty());
    assert_eq!(fs::read_dir(fixture.0.join("sessions"))?.count(), 3);
    Ok(())
}

#[test]
fn selected_load_ignores_other_files_but_rejects_unsafe_selected_data()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let valid = checkpoint("valid", 1);
    let broken = SessionId::new("broken")?;
    write_fixture(&store, &broken, b"{broken")?;
    store.initialize(&valid, &[])?;
    assert_eq!(store.load(valid.session())?.unwrap().checkpoint(), &valid);
    assert!(store.load(&broken).is_err());

    let alias = fixture.0.join("outside.json");
    let selected = fixture.snapshot(valid.session());
    fs::hard_link(&selected, &alias)?;
    let error = store.load(valid.session()).unwrap_err();
    assert_eq!(error.category(), ErrorCategory::StorageFailure);
    assert_eq!(
        error.message(),
        "private Windows session snapshot could not be read"
    );
    assert_eq!(fs::read(&alias)?, fs::read(selected)?);
    Ok(())
}

#[test]
fn wrong_identity_invalid_sources_and_operation_records_fail_closed()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let saved = checkpoint("session-a", 1);
    let id = saved.session();
    let other = SessionId::new("session-b")?;
    for invalid in [
        record(id, 2, ModelContextItem::user_text("sequence gap")?),
        record(&other, 1, ModelContextItem::user_text("wrong identity")?),
    ] {
        assert!(store.initialize(&saved, &[invalid]).is_err());
        assert!(store.load(id)?.is_none());
    }
    let intent = ToolIntentRecord {
        run: RunId::new("historical-run")?,
        call: CallId::new("historical-call")?,
        tool: ToolId::new("host_write", M0_REVISION)?,
        args: NormalizedArgs::new(r#"{"path":"never-written"}"#)?,
        scope: ApprovedScope::new("historical-approval")?,
    };
    let snapshot = std::slice::from_ref(&saved);
    write_fixture(&store, &other, &encode(snapshot, &[], &[], &[])?)?;
    let error = store.load(&other).unwrap_err();
    assert_eq!(
        error.message(),
        "loaded session identity does not match request"
    );
    write_fixture(&store, id, &encode(snapshot, &[intent], &[], &[])?)?;
    let error = store.load(id).unwrap_err();
    assert_eq!(
        error.message(),
        "initial session snapshot contains operation records"
    );
    Ok(())
}

#[test]
fn busy_writer_and_oversized_snapshot_do_not_publish_or_load()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let saved = checkpoint("session-a", 1);
    let lock = store.directory.try_writer()?;
    let error = store.initialize(&saved, &[]).unwrap_err();
    assert_eq!(error.message(), "private Windows session writer is busy");
    assert!(store.load(saved.session())?.is_none());
    drop(lock);
    store.initialize(&saved, &[])?;

    let oversized = SessionId::new("oversized")?;
    write_fixture(&store, &oversized, &vec![b' '; MAX_STORE_BYTES + 1])?;
    let error = store.load(&oversized).unwrap_err();
    assert_eq!(
        error.message(),
        "private Windows session snapshot could not be read"
    );
    assert_eq!(store.load(saved.session())?.unwrap().checkpoint(), &saved);
    Ok(())
}

#[test]
fn old_path_based_stores_remain_unavailable_without_creating_files() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let path = fixture.0.join("session-history");
    assert_eq!(crate::default_data_dir(), None);
    assert!(crate::FileSessionStore::open(&path).is_err());
    assert!(crate::DirectorySessionStore::open(&path).is_err());
    assert!(!path.exists());
    Ok(())
}

fn source(session: &SessionId, sequence: u64, text: &str) -> SourceRecord {
    record(
        session,
        sequence,
        ModelContextItem::user_text(text).unwrap(),
    )
}

fn write_journal(store: &WindowsSessionSnapshots, id: &SessionId, bytes: &[u8]) -> io::Result<()> {
    store
        .directory
        .try_writer()?
        .create_new(OsStr::new(&journal::journal_name(id)), bytes)
}

#[test]
fn source_journal_appends_batches_and_reopens_without_rewriting_initial_snapshot()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let saved = checkpoint("source-journal", 1);
    let id = saved.session();
    let s1 = source(id, 1, "initial");
    let second = [
        source(id, 2, "first in batch"),
        source(id, 3, "second in batch"),
    ];
    let third = source(id, 4, "next batch");
    store.initialize(&saved, std::slice::from_ref(&s1))?;
    let before = fs::read(fixture.snapshot(id))?;
    let guard = store.directory.try_writer()?;
    let busy = store.append_sources(id, &second).unwrap_err();
    assert_eq!(busy.message(), "private Windows session writer is busy");
    drop(guard);
    store.append_sources(id, &second)?;
    assert!(store.append_sources(id, &second).is_err());
    store.append_sources(id, std::slice::from_ref(&third))?;
    drop(store);
    let reopened = fixture.store()?;
    let recovery = reopened.recover(id)?.expect("merged history exists");
    let [s2, s3] = second;
    assert_eq!(recovery.history().checkpoint(), &saved);
    assert_eq!(
        recovery.history().source_records(),
        &[s1.clone(), s2, s3, third]
    );
    assert!(!recovery.has_incomplete_tail());
    assert_eq!(reopened.load(id)?.unwrap().source_records(), &[s1]);
    assert_eq!(fs::read(fixture.snapshot(id))?, before);
    Ok(())
}

#[test]
fn incomplete_last_batch_is_reported_as_tail_and_never_appended_over()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let saved = checkpoint("tail", 1);
    let id = saved.session();
    store.initialize(&saved, &[])?;
    let accepted = source(id, 1, "complete source");
    store.append_sources(id, std::slice::from_ref(&accepted))?;
    let name = journal::journal_name(id);
    let path = fixture.0.join("sessions").join(&name);
    let complete = fs::read(&path)?;
    // Inject a synthetic interrupted write. The first record in the
    // incomplete JSON batch must not escape as accepted history.
    let item = source_record_value(&source(id, 2, "should not be recovered"));
    let partial = format!(r#"{{"revision":1,"kind":"source_batch","record":[{item},"#);
    store.directory.try_writer()?.append_existing(
        OsStr::new(&name),
        &complete,
        partial.as_bytes(),
        MAX_STORE_BYTES,
    )?;
    drop(store);
    let reopened = fixture.store()?;
    let recovered = reopened.recover(id)?.expect("complete prefix survives");
    assert!(recovered.has_incomplete_tail());
    assert_eq!(recovered.history().source_records(), &[accepted]);
    let before = fs::read(&path)?;
    let error = reopened
        .append_sources(id, &[source(id, 2, "refused")])
        .unwrap_err();
    assert_eq!(
        error.message(),
        "Windows session source journal has an incomplete tail"
    );
    assert_eq!(fs::read(path)?, before);
    Ok(())
}

#[test]
fn corrupt_complete_lines_and_non_source_records_are_not_recovered()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    for (id, bytes) in [
        ("bad-json", b"{invalid\npartial".to_vec()),
        (
            "wrong-kind",
            b"{\"revision\":1,\"kind\":\"intent\",\"record\":{}}\n".to_vec(),
        ),
        (
            "empty-batch",
            b"{\"revision\":1,\"kind\":\"source_batch\",\"record\":[]}\n".to_vec(),
        ),
        ("gap", {
            let id = SessionId::new("gap")?;
            let record = source_record_value(&source(&id, 2, "bad sequence"));
            format!("{{\"revision\":1,\"kind\":\"source_batch\",\"record\":[{record}]}}\n")
                .into_bytes()
        }),
    ] {
        let saved = checkpoint(id, 1);
        store.initialize(&saved, &[])?;
        write_journal(&store, saved.session(), &bytes)?;
        assert!(store.recover(saved.session()).is_err(), "{id}");
        assert!(
            store
                .append_sources(saved.session(), &[source(saved.session(), 1, "no append")])
                .is_err()
        );
    }
    let unrelated = checkpoint("unrelated", 1);
    store.initialize(&unrelated, &[])?;
    assert!(store.recover(unrelated.session())?.is_some());
    Ok(())
}

#[test]
fn orphan_journal_is_not_treated_as_a_missing_or_recovered_session()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store()?;
    let saved = checkpoint("orphan", 1);
    let id = saved.session();
    assert!(store.recover(id)?.is_none());
    assert!(
        store
            .append_sources(id, &[source(id, 1, "cannot append")])
            .is_err()
    );
    assert_eq!(fs::read_dir(fixture.0.join("sessions"))?.count(), 1); // Writer lock only.
    write_journal(&store, id, b"partial")?;
    let error = store.recover(id).unwrap_err();
    assert_eq!(
        error.message(),
        "Windows session source journal has no initial snapshot"
    );
    assert!(store.initialize(&saved, &[]).is_err());
    assert!(!fixture.snapshot(id).exists());
    Ok(())
}
