use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> io::Result<Self> {
        for _ in 0..32 {
            let path = std::env::temp_dir().join(format!(
                "nxa-app-data-{}-{}",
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
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("Windows app-data fixture cleanup failed: {error}");
        }
    }
}

fn assert_overlap(result: io::Result<AppData>) {
    let error = result.err().expect("expected project overlap refusal");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(error.to_string(), project_overlap().to_string());
}

#[test]
fn windows_known_folder_opens_without_provisioning_app_data() -> io::Result<()> {
    // The only test that queries the real Known Folder. Read directory
    // metadata only; never open or create the real nxa app-data directory.
    BoundRoot::open(&known_local_app_data()?)?;
    eprintln!("app data: current-user Local AppData bound without provisioning");
    Ok(())
}

#[test]
fn project_history_is_exclusive_and_does_not_follow_the_default_project_label() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let base = fixture.0.join("local");
    let one = fixture.0.join("project-one");
    let two = fixture.0.join("project-two");
    for path in [&base, &one, &two] {
        fs::create_dir(path)?;
    }
    let (first, lease) = AppData::open_project_sessions_at(&base, &one)?;
    assert!(AppData::open_project_sessions_at(&base, &one).is_err());
    let (second, _other_lease) = AppData::open_project_sessions_at(&base, &two)?;
    let first_identity = first.identity()?;
    assert_ne!(first_identity, second.identity()?);
    drop((first, lease));
    let target = fixture.0.join("renamed-project");
    fs::rename(one, &target)?;
    let (reopened, _lease) = AppData::open_project_sessions_at(&base, &target)?;
    assert_eq!(reopened.identity()?, first_identity);
    Ok(())
}

#[test]
fn app_areas_are_lazy_distinct_and_keep_their_ancestry_bound() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let base = fixture.0.join("Local App Data");
    fs::create_dir(&base)?;
    // A sibling with a similar spelling is not an overlap.
    let project = base.join("nxa-checkout");
    fs::create_dir(&project)?;
    let storage = AppData::open_at(&base, &project)?;
    let root = base.join(APP_ROOT);
    assert_eq!(fs::read_dir(&root)?.count(), 0);
    let config = storage.open_area(AppDataArea::Config)?;
    assert_eq!(fs::read_dir(&root)?.count(), 1);
    let sessions = storage.open_area(AppDataArea::Sessions)?;
    let logs = storage.open_area(AppDataArea::Logs)?;
    let (webview, profile) = storage.open_webview_profile()?;
    assert_eq!(
        BoundRoot::open(&profile)?.identity(),
        webview.identity()?,
        "the named profile refers to the held private directory"
    );
    drop(storage);
    assert!(fs::rename(&root, base.join("renamed")).is_err());

    // Use the same leaf in four independently writable areas.
    let name = OsStr::new("state");
    let mut config_writer = config.try_writer()?;
    let mut session_writer = sessions.try_writer()?;
    config_writer.create_new(name, b"synthetic configuration")?;
    session_writer.create_new(name, b"synthetic session")?;
    assert_eq!(logs.read(name, 64)?, None);
    assert_eq!(webview.read(name, 64)?, None);
    logs.try_writer()?.create_new(name, b"synthetic log")?;
    webview
        .try_writer()?
        .create_new(name, b"synthetic web data")?;
    assert_eq!(
        fs::read(root.join(r"config\state"))?,
        b"synthetic configuration"
    );
    assert_eq!(
        fs::read(root.join(r"sessions\state"))?,
        b"synthetic session"
    );
    assert_eq!(fs::read(root.join(r"logs\state"))?, b"synthetic log");
    assert_eq!(
        fs::read(root.join(r"webview\state"))?,
        b"synthetic web data"
    );
    drop(config_writer);
    drop(session_writer);
    drop((config, sessions, logs, webview));
    fs::rename(&root, base.join("renamed"))?;
    Ok(())
}

#[test]
fn overlap_is_refused_in_both_directions_before_creating_any_area() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let base = fixture.0.join("Local");
    fs::create_dir(&base)?;
    for project in [&fixture.0, &base] {
        assert_overlap(AppData::open_at(&base, project));
        assert!(!base.join(APP_ROOT).exists());
    }
    let project = fixture.0.join("checkout");
    fs::create_dir(&project)?;
    let storage = AppData::open_at(&base, &project)?;
    let root = base.join("NXA");
    let nested = root.join("nested");
    fs::create_dir(&nested)?;
    assert_overlap(AppData::open_at(&base, &root));
    assert_overlap(AppData::open_at(&base, &nested));
    assert_eq!(fs::read_dir(root)?.count(), 1);
    drop(storage);
    Ok(())
}

#[test]
fn redirected_root_and_area_are_refused_without_writing_to_their_targets() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let base = fixture.0.join("Local");
    let project = fixture.0.join("checkout");
    fs::create_dir(&base)?;
    fs::create_dir(&project)?;
    let redirected = base.join("other");
    fs::create_dir(&redirected)?;
    make_junction(&base, APP_ROOT, "other")?;
    let refused = AppData::open_at(&base, &project);
    fs::remove_dir(base.join(APP_ROOT))?;
    assert_denied(refused);

    let app = AppData::open_at(&base, &project)?;
    let root = base.join(APP_ROOT);
    make_junction(&root, "logs", r"..\other")?;
    let refused = app.open_area(AppDataArea::Logs);
    fs::remove_dir(root.join("logs"))?;
    assert_denied(refused);
    assert_eq!(fs::read_dir(redirected)?.count(), 0);
    Ok(())
}

fn make_junction(parent: &Path, name: &str, target: &str) -> io::Result<()> {
    let windows = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("SystemRoot unavailable"))?;
    let status = Command::new(windows.join(r"System32\cmd.exe"))
        .args(["/d", "/c", "mklink", "/j", name, target])
        .current_dir(parent)
        .status()?;
    assert!(status.success(), "junction fixture creation failed");
    Ok(())
}

fn assert_denied<T>(refused: io::Result<T>) {
    let error = refused.err().expect("expected app-data junction refusal");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{error}");
}
