#![cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::num::NonZeroU32;
use std::path::PathBuf;

use nxa_windows::mxc::{NetworkPolicy, ProcessRequest, probe_config};

// The fixture wrapper verifies the MXC binary and owns the disposable root.
#[test]
#[ignore = "run through mxc-beta-probe.ps1 with the verified native MXC executor"]
fn request_probe_accepts_supported_policy_without_starting_its_workload() -> io::Result<()> {
    let executor = PathBuf::from(fixture_var("NXA_MXC_PROBE_EXECUTOR"));
    let root = PathBuf::from(fixture_var("NXA_MXC_PROBE_ROOT"));
    let windows = fixture_var("NXA_MXC_PROBE_WINDOWS");
    let local_app_data = fixture_var("NXA_MXC_PROBE_LOCALAPPDATA");
    let powershell = fixture_var("NXA_MXC_PROBE_POWERSHELL");
    let powershell_dir = fixture_var("NXA_MXC_PROBE_POWERSHELL_DIR");
    let checkout = root.join("checkout");
    fs::create_dir(&checkout)?;
    let protected = checkout.join("protected.txt");
    let marker = checkout.join("probe-ran.txt");
    fs::write(&protected, b"synthetic sentinel")?;
    let request = ProcessRequest {
        executable: &powershell,
        arguments: &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[IO.File]::WriteAllText('probe-ran.txt', 'unexpected launch')",
        ],
        checkout: checkout.to_str().expect("Unicode fixture path"),
        system_root: &windows,
        local_app_data: &local_app_data,
        read_only_paths: &[&powershell_dir],
        denied_paths: &[protected.to_str().expect("Unicode fixture path")],
        network: NetworkPolicy::Offline,
        timeout_ms: NonZeroU32::new(5000).unwrap(),
    };
    let valid = root.join("valid.json");
    let encoded = request.to_json()?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&valid)?
        .write_all(encoded.as_bytes())?;
    probe_config(&executor, &valid, request.network)?;
    assert!(!marker.try_exists()?);
    eprintln!("MXC admission: supported request accepted; workload not started");

    let mut incompatible: serde_json::Value = serde_json::from_str(&encoded)?;
    // Same known incompatible request as the existing failed-admission fixture.
    incompatible["processContainer"] = serde_json::json!({ "leastPrivilege": true });
    let rejected = root.join("rejected.json");
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&rejected)?
        .write_all(incompatible.to_string().as_bytes())?;
    let error = probe_config(&executor, &rejected, request.network).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(!marker.try_exists()?);
    assert_eq!(fs::read(protected)?, b"synthetic sentinel");
    eprintln!("MXC admission: incompatible request refused; workload not started");
    Ok(())
}

fn fixture_var(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("missing fixture input: {key}"))
}
