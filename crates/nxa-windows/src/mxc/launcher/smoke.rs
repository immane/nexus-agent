use std::fs::{self, OpenOptions};
use std::io;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;

use crate::mxc::{NetworkPolicy, ProcessRequest};
use crate::ntfs::BoundRoot;

use super::staging::stage_request;
use super::{MAX_PROBE_BYTES, Mode, executor_command, probe_config, run_capture};

const WORKLOAD: &str = r#"
$ErrorActionPreference = 'Stop'
$root = [IO.Directory]::GetCurrentDirectory()
$denied = $false
try {
    [void][IO.File]::ReadAllText((Join-Path $root 'protected.txt'))
} catch [UnauthorizedAccessException] {
    $denied = $true
}
if (-not $denied) { exit 12 }
[IO.File]::AppendAllText((Join-Path $root 'tracked.txt'), '|launched')
[Console]::Out.WriteLine('nxa-launch-stdout')
[Console]::Error.WriteLine('nxa-launch-stderr')
exit 0
"#;

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -LaunchSmoke with the verified native MXC executor"]
fn same_locked_request_launch_smoke() -> io::Result<()> {
    let executor = PathBuf::from(fixture_var("NXA_MXC_PROBE_EXECUTOR"));
    let root = PathBuf::from(fixture_var("NXA_MXC_PROBE_ROOT"));
    let windows = fixture_var("NXA_MXC_PROBE_WINDOWS");
    let local_app_data = fixture_var("NXA_MXC_PROBE_LOCALAPPDATA");
    let powershell = fixture_var("NXA_MXC_PROBE_POWERSHELL");
    let powershell_dir = fixture_var("NXA_MXC_PROBE_POWERSHELL_DIR");
    let checkout = root.join("launch-checkout");
    let tracked = checkout.join("tracked.txt");
    let protected = checkout.join("protected.txt");
    let config = root.join("launch.json");
    let _root = BoundRoot::open(&root)?;
    let checkout_binding = BoundRoot::open(&checkout)?;
    let tracked_leaf = Path::new("tracked.txt");
    let tracked_id = checkout_binding
        .open_file(tracked_leaf)?
        .stamp()?
        .identity();
    assert_eq!(fs::read(&tracked)?, b"original");
    assert_eq!(fs::read(&protected)?, b"synthetic sentinel");
    let request = ProcessRequest {
        executable: &powershell,
        arguments: &["-NoProfile", "-NonInteractive", "-Command", WORKLOAD],
        checkout: checkout.to_str().expect("Unicode fixture path"),
        system_root: &windows,
        local_app_data: &local_app_data,
        read_only_paths: &[&powershell_dir],
        denied_paths: &[protected.to_str().expect("Unicode fixture path")],
        network: NetworkPolicy::Offline,
        timeout_ms: NonZeroU32::new(8000).unwrap(),
    };
    let encoded = request.to_json()?;
    let locked = stage_request(&config, encoded.as_bytes())?;
    assert_eq!(
        OpenOptions::new()
            .write(true)
            .open(&config)
            .unwrap_err()
            .raw_os_error(),
        Some(ERROR_SHARING_VIOLATION as i32),
        "a second writer must not be able to change the request",
    );

    probe_config(&executor, &config, request.network)?;
    assert_eq!(
        fs::read(&tracked)?,
        b"original",
        "the probe ran the workload"
    );
    let mut command = executor_command(&executor, &config, Mode::FixtureLaunch)?;
    let output = run_capture(&mut command, Duration::from_secs(15), MAX_PROBE_BYTES)?;
    assert!(
        output.status.success(),
        "MXC executor exit: {}",
        output.status
    );
    assert!(contains_line(&output.stdout, b"nxa-launch-stdout"));
    assert!(contains_line(&output.stderr, b"nxa-launch-stderr"));
    assert_eq!(fs::read(&tracked)?, b"original|launched");
    assert_eq!(
        checkout_binding
            .open_file(tracked_leaf)?
            .stamp()?
            .identity(),
        tracked_id,
        "the fixture edit must not replace the file",
    );
    assert_eq!(fs::read(&protected)?, b"synthetic sentinel");
    drop(locked);
    eprintln!(
        "MXC launch smoke: locked request reused; streams at EOF; edit and denied read verified"
    );
    Ok(())
}

pub(super) fn contains_line(stream: &[u8], marker: &[u8]) -> bool {
    stream
        .split(|&byte| byte == b'\n')
        .any(|line| line.strip_suffix(b"\r").unwrap_or(line) == marker)
}

pub(super) fn fixture_var(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("missing fixture input: {key}"))
}
