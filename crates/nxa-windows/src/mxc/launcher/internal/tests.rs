use std::fs::{self, OpenOptions};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::mxc::NetworkPolicy;

use super::*;

const CRASH_TEST: &str = "mxc::launcher::internal::tests::request_owner_worker";
const CHILD_ENV: &str = "NXA_MXC_PRIVATE_LEASE_CHILD";
const DATA: &[u8] = br#"{"fixture":"synthetic"}"#;

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -PrivateStaging"]
fn private_stage_no_clobber_and_locked_handoff() -> io::Result<()> {
    let space = fixture("stage-lock")?;
    let storage = open_fixture(&space)?;
    assert_eq!(
        BoundRoot::open(&storage.path)?.identity(),
        BoundRoot::open(&space.join(r"app-data\nxa\mxc"))?.identity(),
    );
    let (first, mut lease) = storage.create()?;
    lease.write_request(DATA)?;
    assert_eq!(fs::read(&first)?, DATA);
    assert!(OpenOptions::new().write(true).open(&first).is_err());
    assert!(fs::rename(&first, storage.path.join("other.json")).is_err());
    let duplicate = storage.area.create_ephemeral(first.file_name().unwrap());
    assert!(
        duplicate.is_err(),
        "the existing private request was replaced"
    );
    assert_eq!(fs::read(&first)?, DATA);
    let (second, mut other) = storage.create()?;
    other.write_request(b"other synthetic request")?;
    assert_ne!(first, second);
    lease.finish()?;
    assert!(!first.try_exists()?);
    assert_eq!(fs::read(&second)?, b"other synthetic request");
    other.finish()?;
    assert!(fs::read_dir(&storage.path)?.next().is_none());
    eprintln!(
        "MXC private staging: host-only placement, named read, pinned bytes, and per-request cleanup"
    );
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -PrivateStaging"]
fn private_stage_refuses_overlap_unprotected_area_and_junction() -> io::Result<()> {
    let space = fixture("stage-placement")?;
    let base = space.join("app-data");
    assert!(InternalStaging::open_fixture(&space, &base).is_err());
    assert!(!base.join("nxa").try_exists()?);

    let app = AppData::open_at(&base, &space.join("checkout"))?;
    // The parent is private; a separately created child that inherits no
    // protected owner-only DACL must not be repaired or used.
    let unprotected = base.join(r"nxa\mxc");
    fs::create_dir(&unprotected)?;
    assert!(open_fixture(&space).is_err());
    assert!(fs::read_dir(&unprotected)?.next().is_none());
    fs::remove_dir(&unprotected)?;

    let redirected = base.join("redirected");
    fs::create_dir(&redirected)?;
    let system_root =
        PathBuf::from(std::env::var_os("NXA_MXC_PROBE_WINDOWS").expect("use native MXC batch"));
    let status = Command::new(system_root.join(r"System32\cmd.exe"))
        .args(["/d", "/c", "mklink", "/j", "mxc", r"..\redirected"])
        .current_dir(base.join("nxa"))
        .status()?;
    assert!(status.success(), "junction fixture creation failed");
    let refused = open_fixture(&space);
    fs::remove_dir(&unprotected)?;
    assert!(refused.is_err());
    assert!(fs::read_dir(redirected)?.next().is_none());
    drop(app);
    eprintln!("MXC private staging: overlapping checkout, unprotected area, and junction refused");
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -PrivateStaging"]
fn private_stage_owner_termination_removes_request() -> io::Result<()> {
    let space = fixture("stage-termination")?;
    let storage = open_fixture(&space)?;
    let mut worker = Worker(
        Command::new(std::env::current_exe()?)
            .args(["--ignored", "--exact", CRASH_TEST])
            .env(CHILD_ENV, &space)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    );
    let ready = space.join("owner-ready");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready.try_exists()? {
        if worker.0.try_wait()?.is_some() || Instant::now() >= deadline {
            return Err(io::Error::other(
                "private request owner did not become ready",
            ));
        }
        thread::sleep(Duration::from_millis(20));
    }
    let entries = fs::read_dir(&storage.path)?.collect::<io::Result<Vec<_>>>()?;
    assert_eq!(entries.len(), 1);
    assert_eq!(fs::read(entries[0].path())?, DATA);
    worker.0.kill()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while worker.0.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            return Err(io::Error::other("private request owner did not exit"));
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(fs::read_dir(&storage.path)?.next().is_none());
    eprintln!("MXC private staging: request automatically removed after owner termination");
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -PrivateStaging"]
fn private_stage_reports_cleanup_while_a_reader_holds_the_request() -> io::Result<()> {
    let space = fixture("stage-reader")?;
    let storage = open_fixture(&space)?;
    let (path, mut lease) = storage.create()?;
    lease.write_request(DATA)?;
    let reader = fs::File::open(&path)?;
    assert!(
        lease.finish().is_err(),
        "cleanup reported success while the request was still open"
    );
    drop(reader);
    assert!(fs::read_dir(&storage.path)?.next().is_none());
    eprintln!("MXC private staging: held reader prevents acknowledged cleanup");
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -PrivateStaging"]
fn private_stage_rejected_probe_leaves_no_request() -> io::Result<()> {
    let space = fixture("stage-rejected")?;
    let storage = open_fixture(&space)?;
    let executor =
        PathBuf::from(std::env::var_os("NXA_MXC_PROBE_EXECUTOR").expect("use native MXC batch"));
    let checkout = space.join("checkout");
    let required = |key| std::env::var(key).map_err(io::Error::other);
    let program = required("NXA_MXC_PROBE_POWERSHELL")?;
    let system_root = required("NXA_MXC_PROBE_WINDOWS")?;
    let local_app_data = required("NXA_MXC_PROBE_LOCALAPPDATA")?;
    let program_dir = required("NXA_MXC_PROBE_POWERSHELL_DIR")?;
    let request = ProcessRequest {
        executable: &program,
        arguments: &["-NoProfile", "-NonInteractive", "-Command", "exit 93"],
        checkout: path_text(&checkout)?,
        system_root: &system_root,
        local_app_data: &local_app_data,
        read_only_paths: &[&program_dir],
        denied_paths: &[],
        network: NetworkPolicy::Offline,
        timeout_ms: std::num::NonZeroU32::new(3000).unwrap(),
    };
    let mut value: serde_json::Value = serde_json::from_str(&request.to_json()?)?;
    value["processContainer"] = serde_json::json!({ "leastPrivilege": true });
    let (config, mut lease) = storage.create()?;
    lease.write_request(value.to_string().as_bytes())?;
    let mut command = executor_command(&executor, &config, Mode::Probe)?;
    let probe = run_controlled(&mut command, PROBE_TIMEOUT, MAX_PROBE_BYTES, |_, _| {
        Ok(false)
    });
    lease.finish()?;
    let probe = probe?;
    assert_eq!(probe.completion, Completion::Exited);
    assert!(!probe.status.success());
    let reply: serde_json::Value = serde_json::from_slice(&probe.stdout)?;
    assert!(
        reply["error"]
            .as_str()
            .is_some_and(|error| error.contains("LPAC")),
        "the probe must have read the request and rejected LPAC"
    );
    assert!(fs::read_dir(&storage.path)?.next().is_none());
    eprintln!("MXC private staging: rejected native probe left no request");
    Ok(())
}

#[test]
#[ignore = "child fixture only"]
fn request_owner_worker() -> io::Result<()> {
    let space = PathBuf::from(std::env::var_os(CHILD_ENV).expect("missing child fixture input"));
    let storage = open_fixture(&space)?;
    let (_path, mut lease) = storage.create()?;
    lease.write_request(DATA)?;
    fs::write(space.join("owner-ready"), b"ready")?;
    thread::sleep(Duration::from_secs(30));
    lease.finish()
}

struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait() {
            let _ = self.0.kill();
        }
    }
}

fn fixture(name: &str) -> io::Result<PathBuf> {
    let root = PathBuf::from(std::env::var_os("NXA_MXC_PROBE_ROOT").expect("use native MXC batch"));
    let space = root.join(name);
    fs::create_dir(&space)?;
    fs::create_dir(space.join("checkout"))?;
    fs::create_dir(space.join("app-data"))?;
    Ok(space)
}

fn open_fixture(space: &Path) -> io::Result<InternalStaging> {
    InternalStaging::open_fixture(&space.join("checkout"), &space.join("app-data"))
}
