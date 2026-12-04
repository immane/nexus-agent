use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{AdapterKind, CredentialRef, ModelEntry, ProviderProfile};

use super::*;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> io::Result<Self> {
        for _ in 0..32 {
            let path = std::env::temp_dir().join(format!(
                "nxa-win-config-{}-{}",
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

    fn store(&self, name: &str) -> io::Result<WindowsConfigStore> {
        Ok(WindowsConfigStore {
            directory: PrivateDirectory::open_or_create(&self.0, OsStr::new(name))?,
        })
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("Windows configuration fixture cleanup failed: {error}");
        }
    }
}

fn config() -> UserConfig {
    let mut config = UserConfig::default_config();
    config
        .add_provider(
            ProviderProfile::new(
                "synthetic",
                "Synthetic profile",
                AdapterKind::Direct,
                Some("https://example.invalid".to_owned()),
                CredentialRef::env_var("NXA_TEST_SYNTHETIC_KEY").unwrap(),
                "fixture-model",
            )
            .unwrap(),
        )
        .unwrap();
    config
        .add_model(ModelEntry::new("fixture-model", "synthetic", "fixture-model").unwrap())
        .unwrap();
    config
}

#[test]
fn initial_save_round_trips_and_never_replaces() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store("config")?;
    let config = config();
    assert!(store.load()?.is_none());
    store.initialize(&config)?;
    drop(store);

    let store = fixture.store("CONFIG")?;
    assert_eq!(store.load()?, Some(config.clone()));
    let path = fixture.0.join("config").join(CONFIG_FILE_NAME);
    assert_eq!(fs::read_to_string(&path)?, config.to_json());
    let error = store.initialize(&UserConfig::default_config()).unwrap_err();
    assert_eq!(error.message(), "Windows configuration already exists");
    assert_eq!(store.load()?, Some(config));
    assert!(!path.with_file_name("credentials.json").exists());
    assert_eq!(fs::read_dir(path.parent().unwrap())?.count(), 2);
    Ok(())
}

#[test]
fn private_documents_still_enforce_encoding_revision_and_size_limits()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    for (name, bytes, kind) in [
        (
            "malformed",
            b"{malformed".to_vec(),
            ConfigErrorKind::Invalid,
        ),
        ("utf8", vec![0xff], ConfigErrorKind::Invalid),
        (
            "revision",
            br#"{"revision":100,"providers":[],"models":[]}"#.to_vec(),
            ConfigErrorKind::UnsupportedRevision,
        ),
        (
            "oversized",
            vec![b' '; MAX_DOCUMENT_BYTES + 1],
            ConfigErrorKind::Invalid,
        ),
    ] {
        let store = fixture.store(name)?;
        store
            .directory
            .try_writer()?
            .create_new(OsStr::new(CONFIG_FILE_NAME), &bytes)?;
        assert_eq!(store.load().unwrap_err().kind(), kind, "{name}");
        assert!(store.initialize(&config()).is_err());
        assert_eq!(
            fs::read(fixture.0.join(name).join(CONFIG_FILE_NAME))?,
            bytes
        );
    }
    Ok(())
}

#[test]
fn busy_writer_prevents_initialization_until_released() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store("config")?;
    let writer = store.directory.try_writer()?;
    let config = config();
    let error = store.initialize(&config).unwrap_err();
    assert_eq!(
        error.message(),
        "private Windows configuration writer is busy"
    );
    assert!(store.load().is_err());
    assert!(store.load_initial()?.is_none());
    drop(writer);
    store.initialize(&config)?;
    assert_eq!(store.load()?, Some(config));
    Ok(())
}

#[test]
fn managed_key_reopens_survives_other_edits_rotates_and_is_removed()
-> Result<(), Box<dyn std::error::Error>> {
    let first = "synthetic-first-key";
    let second = "synthetic-second-key";
    let fixture = Fixture::new()?;
    let store = fixture.store("config")?;
    let initial = UserConfig::default_config();
    let mut registered = config();
    let mut profile = registered.provider("synthetic").unwrap().clone();
    profile.credential = CredentialRef::stored("synthetic")?;
    registered.upsert_provider(profile)?;
    store.update(&initial, &registered, Some(("synthetic", first)))?;
    drop(store);
    let store = fixture.store("config")?;
    assert_eq!(store.load()?.as_ref(), Some(&registered));
    assert_eq!(store.resolve_stored(&registered, "synthetic")?, first);
    assert!(!crate::summary(&registered).to_string().contains(first));
    assert!(!registered.to_json().contains(first));

    let mut next = registered.clone();
    next.add_favourite("fixture-model")?;
    store.update(&registered, &next, None)?;
    assert!(store.resolve_stored(&registered, "synthetic").is_err());
    assert_eq!(store.resolve_stored(&next, "synthetic")?, first);
    store.update(&next, &next, Some(("synthetic", second)))?;
    assert_eq!(store.resolve_stored(&next, "synthetic")?, second);
    let folder = fixture.0.join("config");
    assert!(!folder.join(SLOTS[1]).exists());
    assert!(!fs::read_to_string(folder.join(SLOTS[0]))?.contains(first));
    store.update(&next, &initial, None)?;
    assert!(store.resolve_stored(&initial, "synthetic").is_err());
    assert!(!folder.join(SLOTS[0]).exists());
    assert!(!fs::read_to_string(folder.join(SLOTS[1]))?.contains(second));
    Ok(())
}

#[test]
fn interrupted_save_recovers_published_slot_but_discards_unpublished_stage()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store("config")?;
    let initial = config();
    store.initialize(&initial)?;
    let mut next = initial.clone();
    next.add_favourite("fixture-model")?;
    store.update(&initial, &next, None)?;
    let newer = snapshot_bytes(2, &initial, &Map::new())?;
    let folder = fixture.0.join("config");
    store
        .directory
        .try_writer()?
        .create_new(OsStr::new(STAGING), &newer[..8])?;
    assert_eq!(store.load()?.as_ref(), Some(&next));
    assert!(!folder.join(STAGING).exists());
    store
        .directory
        .try_writer()?
        .create_new(OsStr::new(SLOTS[1]), &newer)?;
    assert_eq!(store.load()?.as_ref(), Some(&initial));
    assert!(!folder.join(SLOTS[0]).exists());
    assert_eq!(
        fs::read_to_string(folder.join(CONFIG_FILE_NAME))?,
        initial.to_json()
    );
    assert!(store.update(&next, &next, None).is_err());
    Ok(())
}

#[test]
fn aliased_or_locked_snapshot_never_gets_replaced_or_downgraded()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let store = fixture.store("config")?;
    let base = config();
    store.initialize(&base)?;
    let mut initial = base.clone();
    initial.add_favourite("fixture-model")?;
    store.update(&base, &initial, None)?;
    let folder = fixture.0.join("config");
    let current = folder.join(SLOTS[0]);
    let original = fs::read(&current)?;
    let mut next = initial.clone();
    next.remove_favourite("fixture-model")?;

    // A write that cannot retire the old object must fail before publication.
    let reader = fs::File::open(&current)?;
    assert!(store.update(&initial, &next, None).is_err());
    assert!(!folder.join(SLOTS[1]).exists());
    drop(reader);
    let alias = folder.join("TEST.NXA");
    fs::hard_link(&current, &alias)?;
    assert!(store.load().is_err(), "must not downgrade to initial JSON");
    assert!(store.update(&initial, &next, None).is_err());
    assert_eq!(fs::read(alias)?, original);
    assert!(!folder.join(SLOTS[1]).exists());
    Ok(())
}

#[test]
fn hard_linked_config_is_an_error_not_an_absent_document() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = Fixture::new()?;
    let store = fixture.store("config")?;
    let config = config();
    store.initialize(&config)?;
    let path = fixture.0.join("config").join(CONFIG_FILE_NAME);
    let alias = fixture.0.join("alias.json");
    fs::hard_link(&path, &alias)?;
    let error = store.load().unwrap_err();
    assert_eq!(error.kind(), ConfigErrorKind::Io);
    assert_eq!(
        error.message(),
        "private Windows configuration could not be read"
    );
    assert!(store.initialize(&UserConfig::default_config()).is_err());
    assert_eq!(fs::read_to_string(alias)?, config.to_json());
    Ok(())
}

#[test]
fn legacy_paths_cannot_write_or_read_stored_secrets() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let missing = fixture.0.join("missing");
    let config_path = missing.join(CONFIG_FILE_NAME);
    assert_eq!(crate::default_path(), None);
    assert_eq!(crate::credentials_path(), None);
    assert_eq!(
        crate::save(&config(), &config_path).unwrap_err().kind(),
        ConfigErrorKind::Io
    );
    assert_eq!(
        crate::store::save_sidecar(&missing.join("sidecar"), b"synthetic")
            .unwrap_err()
            .kind(),
        ConfigErrorKind::Io
    );
    assert!(!missing.exists());

    let path = fixture.0.join("credentials.json");
    let text = br#"{"synthetic":"synthetic-secret"}"#;
    fs::write(&path, text)?;
    let reference = CredentialRef::stored("synthetic").unwrap();
    let read = crate::resolve_credential_at(&reference, Some(&path)).unwrap_err();
    assert_eq!(read.kind(), ConfigErrorKind::Io);
    assert!(!read.to_string().contains("synthetic-secret"));
    assert!(crate::store_stored_credential_at(&path, "synthetic", "replacement").is_err());
    assert!(crate::remove_stored_credential_at(&path, "synthetic").is_err());
    assert!(crate::remove_stored_credential("synthetic").is_err());
    assert_eq!(fs::read(path)?, text);
    Ok(())
}
