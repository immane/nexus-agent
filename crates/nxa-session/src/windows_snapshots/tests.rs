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

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> io::Result<Self> {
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

    fn store(&self) -> io::Result<WindowsSessionSnapshots> {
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

fn checkpoint(id: &str, logical_revision: u64) -> SessionCheckpoint {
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
