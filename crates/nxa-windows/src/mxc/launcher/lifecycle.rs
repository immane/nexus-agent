use std::fs::{self, OpenOptions};
use std::io;
use std::num::NonZeroU32;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows_sys::Win32::Foundation::{ERROR_SHARING_VIOLATION, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};

use crate::mxc::{NetworkPolicy, ProcessRequest};
use crate::ntfs::BoundRoot;

use super::smoke::{contains_line, fixture_var};
use super::staging::stage_request;
use super::{Completion, MAX_PROBE_BYTES, Mode, executor_command, probe_config, run_controlled};

const WORKLOAD: &str = include_str!("../../../tests/fixtures/mxc-rust-lifecycle-workload.ps1");
const START: &str = concat!(
    "& ([ScriptBlock]::Create([IO.File]::ReadAllText(",
    "(Join-Path ([IO.Directory]::GetCurrentDirectory()) 'workload.ps1')))) -Mode "
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Foreground,
    Cancel,
    MxcTimeout,
    HostDeadline,
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -LaunchLifecycle"]
fn foreground_exit_cleans_up_tree() -> io::Result<()> {
    exercise(Case::Foreground)
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -LaunchLifecycle"]
fn host_cancel_cleans_up_tree() -> io::Result<()> {
    exercise(Case::Cancel)
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -LaunchLifecycle"]
fn mxc_timeout_cleans_up_tree() -> io::Result<()> {
    exercise(Case::MxcTimeout)
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -LaunchLifecycle"]
fn host_watchdog_cleans_up_tree() -> io::Result<()> {
    exercise(Case::HostDeadline)
}

fn exercise(case: Case) -> io::Result<()> {
    let name = match case {
        Case::Foreground => "foreground",
        Case::Cancel => "cancel",
        Case::MxcTimeout => "mxc-timeout",
        Case::HostDeadline => "host-deadline",
    };
    let executor = PathBuf::from(fixture_var("NXA_MXC_PROBE_EXECUTOR"));
    let root = PathBuf::from(fixture_var("NXA_MXC_PROBE_ROOT"));
    let windows = fixture_var("NXA_MXC_PROBE_WINDOWS");
    let local_app_data = fixture_var("NXA_MXC_PROBE_LOCALAPPDATA");
    let powershell = fixture_var("NXA_MXC_PROBE_POWERSHELL");
    let powershell_dir = fixture_var("NXA_MXC_PROBE_POWERSHELL_DIR");
    let checkout = root.join(name);
    let config = root.join(format!("{name}.json"));
    let _root = BoundRoot::open(&root)?;
    fs::create_dir(&checkout)?;
    let _checkout = BoundRoot::open(&checkout)?;
    fs::write(checkout.join("workload.ps1"), WORKLOAD)?;
    let mode = if case == Case::Foreground {
        "Foreground"
    } else {
        "Hold"
    };
    let start = format!("{START}{mode}");
    let (mxc_ms, host_secs) = match case {
        Case::MxcTimeout => (12_000, 28),
        Case::HostDeadline => (60_000, 12),
        _ => (60_000, 16),
    };
    let request = ProcessRequest {
        executable: &powershell,
        arguments: &[
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &start,
        ],
        checkout: checkout.to_str().expect("Unicode fixture path"),
        system_root: &windows,
        local_app_data: &local_app_data,
        read_only_paths: &[&powershell_dir],
        denied_paths: &[],
        network: NetworkPolicy::Offline,
        timeout_ms: NonZeroU32::new(mxc_ms).unwrap(),
    };
    let _locked = stage_request(&config, request.to_json()?.as_bytes())?;
    probe_config(&executor, &config, request.network)?;
    assert!(!checkout.join("ready.txt").try_exists()?);

    let mut live = None;
    let mut command = executor_command(&executor, &config, Mode::FixtureLaunch)?;
    let outcome = run_controlled(
        &mut command,
        Duration::from_secs(host_secs),
        MAX_PROBE_BYTES,
        |stdout, stderr| {
            if live.is_some()
                || !contains_line(stdout, b"nxa-lifecycle-ready")
                || !contains_line(stderr, b"nxa-lifecycle-stderr")
                || !checkout.join("ready.txt").try_exists()?
            {
                return Ok(false);
            }
            if fs::read(checkout.join("ready.txt"))? != b"ready" {
                return Err(io::Error::other("invalid lifecycle readiness marker"));
            }
            live = Some(LiveTree::observe(&checkout)?);
            eprintln!("MXC lifecycle {name}: both processes alive and holding locks");
            if case == Case::Foreground {
                fs::write(checkout.join("finish.txt"), b"finish")?;
            }
            Ok(case == Case::Cancel)
        },
    )?;
    let tree = live.expect("the host must observe the live tree before termination");
    tree.assert_exited(&checkout)?;
    assert!(contains_line(&outcome.stdout, b"nxa-lifecycle-ready"));
    assert!(contains_line(&outcome.stderr, b"nxa-lifecycle-stderr"));
    match case {
        Case::Foreground => {
            assert_eq!(outcome.completion, Completion::Exited);
            assert!(outcome.status.success());
            assert_eq!(fs::read(checkout.join("foreground-exit.txt"))?, b"normal");
        }
        Case::Cancel => {
            assert_eq!(outcome.completion, Completion::Cancelled);
            assert!(!outcome.status.success());
        }
        Case::MxcTimeout => {
            assert_eq!(outcome.completion, Completion::Exited);
            assert!(!outcome.status.success());
            assert!(
                [&outcome.stdout, &outcome.stderr]
                    .into_iter()
                    .any(|bytes| bytes
                        .windows(9)
                        .any(|part| part.eq_ignore_ascii_case(b"timed out"))),
                "no known MXC timeout diagnostic before the host watchdog"
            );
        }
        Case::HostDeadline => {
            assert_eq!(outcome.completion, Completion::HostDeadline);
            assert!(!outcome.status.success());
        }
    }
    eprintln!(
        "MXC lifecycle {name}: PASS; {:?}; exit {}; both streams EOF; tree gone, locks released",
        outcome.completion, outcome.status
    );
    Ok(())
}

struct LiveTree([OwnedHandle; 2]);

impl LiveTree {
    fn observe(checkout: &Path) -> io::Result<Self> {
        let parent = fixture_pid(checkout, "parent")?;
        let child = fixture_pid(checkout, "child")?;
        if parent == child {
            return Err(io::Error::other("lifecycle fixture PIDs were not distinct"));
        }
        let handles = [process_wait_handle(parent)?, process_wait_handle(child)?];
        for (role, handle) in ["parent", "child"].into_iter().zip(&handles) {
            expect_wait(handle, 0, WAIT_TIMEOUT)?;
            let lock = checkout.join(format!("{role}.lock"));
            match exclusive_open(&lock) {
                Err(error) if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) => {}
                _ => return Err(io::Error::other("lifecycle fixture lock was not held")),
            }
        }
        Ok(Self(handles))
    }

    fn assert_exited(self, checkout: &Path) -> io::Result<()> {
        for (role, handle) in ["parent", "child"].into_iter().zip(&self.0) {
            expect_wait(handle, 2000, WAIT_OBJECT_0)?;
            drop(exclusive_open(&checkout.join(format!("{role}.lock")))?);
            assert!(!checkout.join(format!("{role}-late.txt")).try_exists()?);
        }
        Ok(())
    }
}

fn fixture_pid(checkout: &Path, role: &str) -> io::Result<u32> {
    fs::read_to_string(checkout.join(format!("{role}.pid")))?
        .parse::<NonZeroU32>()
        .map(NonZeroU32::get)
        .map_err(|_| io::Error::other("invalid lifecycle fixture PID"))
}

fn process_wait_handle(pid: u32) -> io::Result<OwnedHandle> {
    // SAFETY: request only a non-inheritable synchronization handle. The
    // observed PID is never used for signaling or termination.
    let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: OpenProcess returned a live handle now owned by this caller.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn expect_wait(handle: &OwnedHandle, millis: u32, expected: u32) -> io::Result<()> {
    // SAFETY: the owned process handle remains live for the bounded wait.
    let state = unsafe { WaitForSingleObject(handle.as_raw_handle(), millis) };
    if state != expected {
        return Err(io::Error::other(format!(
            "unexpected fixture process wait: {state:#x} (expected {expected:#x})"
        )));
    }
    Ok(())
}

fn exclusive_open(path: &Path) -> io::Result<fs::File> {
    OpenOptions::new().write(true).share_mode(0).open(path)
}
