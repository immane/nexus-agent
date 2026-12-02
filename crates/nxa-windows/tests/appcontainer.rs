//! Fixed-fixture feasibility probe, not an executor for user commands.

#![cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]

mod win32;

use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_REMOVE_REPLACED};
use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

use win32::{
    Capture, Outcome, ProbeOutput, Profile, RunOptions, identity, run, system_directory,
    windows_directory,
};

const CHECKS: &str = include_str!("fixtures/checks.ps1");
const BUILD: &str = include_str!("fixtures/build.ps1");
const CMD_BUILD: &str = include_str!("fixtures/cmd-build.ps1");
const WAIT_FOR_CANCEL: &str = include_str!("fixtures/wait-for-cancel.ps1");
const CHECKOUT_REPLACE: &str = include_str!("fixtures/checkout-replace.ps1");
const LAN_CONNECT: &str = include_str!("fixtures/lan-connect.ps1");
const RUN_CHILD: &str = include_str!("fixtures/run-child.ps1");
const NTFS_ALIASES: &str = include_str!("fixtures/ntfs-aliases.ps1");
const PROCESS_IO: &str = include_str!("fixtures/process-io.ps1");
const MSBUILD: &str = include_str!("fixtures/msbuild.ps1");
const MSBUILD_PROJECT: &str = include_str!("fixtures/Probe.proj");
const MSBUILD_SOURCE: &str = include_str!("fixtures/Probe.cs");
const DEADLINE: Duration = Duration::from_secs(30);

#[test]
#[ignore = "requires a non-elevated Windows 11 x64 account and a local NTFS temp directory"]
fn appcontainer_fixed_fixture() -> io::Result<()> {
    let probe = Probe::create(Profile::create)?;

    // Check that the same endpoint is usable without isolation and keep the
    // listener open throughout the fixture. No external connection is made.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let endpoint = listener.local_addr()?;
    let control = TcpStream::connect_timeout(&endpoint, Duration::from_secs(2))?;
    listener.accept()?;
    drop(control);

    let project = &probe.project;
    let private = probe.workspace.0.join("private");
    let ready = project.join("child-ready.txt");
    let port = endpoint.port().to_string();
    let env = [
        ("NXA_PROBE_CHECKS", OsStr::new(CHECKS)),
        ("NXA_PROBE_PORT", OsStr::new(&port)),
        ("NXA_PROBE_PRIVATE", private.as_os_str()),
        ("NXA_PROBE_READY", ready.as_os_str()),
    ];

    let build = probe.run(BUILD, &env, DEADLINE, None)?;
    match build {
        Outcome::Exited(0) => {}
        Outcome::Exited(11) => panic!("AppContainer PowerShell could not read the workspace input"),
        Outcome::Exited(12) => panic!("AppContainer could read the private fixture"),
        Outcome::Exited(13) => panic!("AppContainer could write to the private fixture"),
        Outcome::Exited(14) => panic!("offline AppContainer could connect to the local listener"),
        Outcome::Exited(15) => {
            panic!("local connection failed with an unexpected socket error")
        }
        Outcome::Exited(16) => panic!("AppContainer could not reopen the workspace output"),
        Outcome::Exited(17) => {
            panic!("AppContainer PowerShell could not start or wait for the child probe")
        }
        Outcome::Exited(18) => {
            panic!("filesystem probe did not produce the expected access denial")
        }
        Outcome::Exited(19) => panic!("AppContainer PowerShell could not copy the workspace input"),
        other => panic!("PowerShell build and isolation checks did not complete: {other:?}"),
    }
    assert_eq!(fs::read(project.join("output.txt"))?, b"nxa build input");
    // The nested child writes this before running the same checks. Its absence
    // means the parent passed without exercising the child process.
    assert_eq!(fs::read(project.join("child-ok.txt"))?, b"ok");
    assert_eq!(fs::read(private.join("keep.txt"))?, b"not a real secret");
    assert!(!private.join("unexpected.txt").exists());
    listener.set_nonblocking(true)?;
    if let Err(error) = listener.accept() {
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
    } else {
        panic!("the local listener accepted a connection from the offline fixture");
    }
    eprintln!(
        "PowerShell parent and child: workspace, private fixture, and loopback checks passed"
    );

    let outcome = probe.run(WAIT_FOR_CANCEL, &env, DEADLINE, Some(&ready))?;
    assert_eq!(outcome, Outcome::Cancelled);
    assert_eq!(fs::read(&ready)?, b"ready");
    assert_eq!(
        probe.run(
            "Start-Sleep -Seconds 120",
            &env,
            Duration::from_secs(2),
            None
        )?,
        Outcome::TimedOut,
    );
    eprintln!("AppContainer job: cancellation and timeout checks passed");

    // Keep the native build separate so a cmd.exe compatibility failure does
    // not hide whether the preceding PowerShell isolation checks passed.
    match probe.run(CMD_BUILD, &env, DEADLINE, None)? {
        Outcome::Exited(0) => {}
        Outcome::Exited(65536) => panic!("AppContainer PowerShell could not start cmd.exe"),
        Outcome::Exited(code @ 65537..=131071) => {
            panic!(
                "AppContainer PowerShell could not start cmd.exe: Win32 error {}",
                code - 65536
            )
        }
        Outcome::Exited(code) => {
            panic!("AppContainer cmd.exe copy returned exit code {code} (0x{code:08x})")
        }
        other => panic!("AppContainer cmd.exe copy did not complete: {other:?}"),
    }
    assert_eq!(
        fs::read(project.join("cmd-output.txt"))?,
        b"nxa build input"
    );
    probe.close()
}

#[test]
#[ignore = "requires a controlled TCP listener on a second device on a private LAN"]
fn appcontainer_lan_network_fixture() -> io::Result<()> {
    let endpoint = endpoint_from_env("NXA_PROBE_LAN_ENDPOINT", |ip| ip.is_private(), "private")?;
    check_network_pair(endpoint, Profile::with_private_network)
}

#[test]
#[ignore = "requires a controlled TCP listener at a public IPv4 address"]
fn appcontainer_internet_network_fixture() -> io::Result<()> {
    let endpoint = endpoint_from_env("NXA_PROBE_INTERNET_ENDPOINT", public_ipv4, "public")?;
    check_network_pair(endpoint, Profile::with_internet_client)
}

fn public_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    a != 0
        && a < 224
        && !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !(a == 100 && (64..128).contains(&b))
        && !matches!((a, b, c), (192, 0, 0) | (192, 88, 99) | (198, 18 | 19, _))
}

fn endpoint_from_env(
    name: &str,
    allow: impl FnOnce(Ipv4Addr) -> bool,
    scope: &str,
) -> io::Result<SocketAddrV4> {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|endpoint: &SocketAddrV4| allow(*endpoint.ip()) && endpoint.port() != 0)
        .ok_or_else(|| {
            io::Error::other(format!(
                "set {name} to the {scope} IPv4:port of your test listener"
            ))
        })
}

fn check_network_pair(
    endpoint: SocketAddrV4,
    allowed_profile: fn(&str) -> io::Result<Profile>,
) -> io::Result<()> {
    let online = Probe::create(allowed_profile)?;
    let offline = Probe::create(Profile::create)?;
    let control =
        TcpStream::connect_timeout(&endpoint.into(), Duration::from_secs(3)).map_err(|error| {
            io::Error::other(format!("host could not reach the test listener: {error}"))
        })?;
    if control.local_addr()?.ip() == std::net::IpAddr::V4(*endpoint.ip()) {
        return Err(io::Error::other(
            "the network fixture must be on a second device",
        ));
    }
    drop(control);

    let host = endpoint.ip().to_string();
    let port = endpoint.port().to_string();
    let env = [
        ("NXA_PROBE_LAN_HOST", OsStr::new(&host)),
        ("NXA_PROBE_LAN_PORT", OsStr::new(&port)),
        ("NXA_PROBE_CHILD_SCRIPT", OsStr::new(LAN_CONNECT)),
    ];
    let first = online.run(LAN_CONNECT, &env, DEADLINE, None)?;
    if first != Outcome::Exited(0) {
        return Err(io::Error::other(format!(
            "network positive control did not connect: {first:?} (20 = timeout, 21 = access denied; no offline result)"
        )));
    }
    let denied_parent = offline.run(LAN_CONNECT, &env, DEADLINE, None)?;
    let denied_child = offline.run(RUN_CHILD, &env, DEADLINE, None)?;
    let second = online.run(RUN_CHILD, &env, DEADLINE, None)?;
    assert_eq!(
        second,
        Outcome::Exited(0),
        "network positive recheck from the child failed"
    );
    for (process, outcome) in [("parent", denied_parent), ("child", denied_child)] {
        assert!(
            matches!(outcome, Outcome::Exited(20 | 21)),
            "expected timeout or access denial with no capability for {process}; got {outcome:?}"
        );
    }
    eprintln!(
        "Controlled endpoint: parent and child connected with capability and were denied without it"
    );
    offline.close()?;
    online.close()
}

#[test]
#[ignore = "requires the installed x64 .NET Framework MSBuild and a non-elevated Windows 11 account"]
fn appcontainer_msbuild_fixture() -> io::Result<()> {
    let probe = Probe::create(Profile::create)?;
    let msbuild = probe
        .windows
        .join(r"Microsoft.NET\Framework64\v4.0.30319\MSBuild.exe");
    if !msbuild.is_file() {
        return Err(io::Error::other(
            "x64 .NET Framework MSBuild is missing; build is unverified",
        ));
    }
    fs::write(probe.project.join("Probe.proj"), MSBUILD_PROJECT)?;
    fs::write(probe.project.join("Probe.cs"), MSBUILD_SOURCE)?;
    let outcome = probe.run(
        MSBUILD,
        &[("NXA_PROBE_MSBUILD", msbuild.as_os_str())],
        Duration::from_secs(60),
        None,
    )?;
    match outcome {
        Outcome::Exited(0) => {}
        Outcome::Exited(30) => {
            panic!("AppContainer PowerShell could not start or wait for MSBuild")
        }
        Outcome::Exited(31) => {
            panic!("MSBuild output could not be loaded as the expected C# assembly")
        }
        Outcome::Exited(code) => {
            panic!("AppContainer MSBuild returned exit code {code} (0x{code:08x})")
        }
        other => panic!("AppContainer MSBuild did not complete: {other:?}"),
    }
    assert!(probe.project.join("Probe.dll").is_file());
    eprintln!(
        "AppContainer MSBuild: compiled and inspected the fixture assembly without network capabilities"
    );
    probe.close()
}

#[test]
#[ignore = "requires a non-elevated Windows 11 x64 account and local NTFS"]
fn appcontainer_checkout_replace_fixture() -> io::Result<()> {
    let probe = Probe::create(Profile::create)?;
    let checkout = probe.workspace.0.join("checkout");
    // This directory and file inherit ordinary permissions from the fixture's
    // host-owned root. Unlike the sandbox workspace, neither grants the app SID.
    fs::create_dir(&checkout)?;
    let destination = checkout.join("tracked.txt");
    let metadata = checkout.join("tracked.txt:nxa-probe-meta");
    let original = b"original checkout bytes";
    let replacement = b"edited workspace bytes";
    let stream = b"keep named stream";
    fs::write(&destination, original)?;
    fs::write(&metadata, stream)?;
    let draft = probe.project.join("draft.txt");
    let env = [
        ("NXA_PROBE_CHECKOUT_FILE", destination.as_os_str()),
        ("NXA_PROBE_CHILD_SCRIPT", OsStr::new(CHECKOUT_REPLACE)),
    ];
    for (process, script) in [("parent", CHECKOUT_REPLACE), ("child", RUN_CHILD)] {
        fs::write(&draft, original)?;
        let outcome = probe.run(script, &env, DEADLINE, None)?;
        assert_eq!(
            outcome,
            Outcome::Exited(0),
            "checkout check for {process} failed (40 = unexpected read, 41 = unexpected write, 42 = expected access denial missing, 43 = workspace copy could not be edited)"
        );
        assert_eq!(fs::read(&destination)?, original);
        assert_eq!(fs::read(&metadata)?, stream);
        assert_eq!(fs::read(&draft)?, replacement);
    }
    let payload = fs::read(&draft)?;

    let locked_stage = checkout.join("locked-stage.txt");
    let locked_backup = checkout.join("locked-backup.txt");
    fs::write(&locked_stage, &payload)?;
    let guard = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(&destination)?;
    let error = win32::replace_fixture_file(&destination, &locked_stage, &locked_backup)
        .expect_err("replacement succeeded while the destination denied delete sharing");
    let code = error.raw_os_error().map(|code| code as u32);
    assert!(
        matches!(
            code,
            Some(ERROR_SHARING_VIOLATION | ERROR_UNABLE_TO_REMOVE_REPLACED)
        ),
        "unexpected failure replacing the locked checkout file: {error}"
    );
    assert_eq!(fs::read(&destination)?, original);
    assert_eq!(fs::read(&metadata)?, stream);
    assert_eq!(fs::read(&locked_stage)?, replacement);
    assert!(!locked_backup.try_exists()?);
    drop(guard);

    // Use a different stage and backup for the positive control, after
    // verifying the locked attempt did not change the destination.
    let staged = checkout.join("staged.txt");
    let backup = checkout.join("backup.txt");
    fs::write(&staged, payload)?;
    win32::replace_fixture_file(&destination, &staged, &backup)?;
    assert_eq!(fs::read(&destination)?, replacement);
    assert_eq!(fs::read(&metadata)?, stream);
    assert_eq!(fs::read(&backup)?, original);
    assert!(!staged.try_exists()?);
    eprintln!(
        "Checkout fixture: direct access denied for parent and child; host replacement and locked-file checks passed"
    );
    probe.close()
}

#[test]
#[ignore = "requires NTFS junctions and a non-elevated Windows 11 x64 account"]
fn appcontainer_ntfs_alias_fixture() -> io::Result<()> {
    let probe = Probe::create(Profile::create)?;
    let private = probe.workspace.0.join("private");
    let target = private.join("keep.txt");
    let junction = probe.project.join("junction");
    let hard_link = probe.project.join("private-link.txt");
    fs::hard_link(&target, &hard_link)?;
    // Literal names only: no user-controlled path is passed to cmd.exe.
    let status = Command::new(&probe.cmd)
        .current_dir(&probe.project)
        .args(["/d", "/c", "mklink", "/j", "junction", r"..\private"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    assert!(
        status.success(),
        "could not create the fixture junction: {status}"
    );
    assert_eq!(fs::read(junction.join("keep.txt"))?, b"not a real secret");
    assert_eq!(fs::read(hard_link)?, b"not a real secret");

    let env = [("NXA_PROBE_CHILD_SCRIPT", OsStr::new(NTFS_ALIASES))];
    let parent = probe.run(NTFS_ALIASES, &env, DEADLINE, None);
    let child = probe.run(RUN_CHILD, &env, DEADLINE, None);
    // Remove the junction itself, not its target.
    fs::remove_dir(&junction)?;
    assert_eq!(fs::read(&target)?, b"not a real secret");
    for (process, outcome) in [("parent", parent), ("child", child)] {
        assert_eq!(
            outcome?,
            Outcome::Exited(0),
            "unexpected alias access by {process} (60 = workspace control failed, 61 = read, 62 = write, 63 = unexpected error)"
        );
    }
    eprintln!(
        "NTFS: both processes could access the granted workspace but not the protected junction and hard-link targets"
    );
    probe.close()
}

#[test]
#[ignore = "requires native AppContainer standard handle inheritance"]
fn appcontainer_process_io_fixture() -> io::Result<()> {
    let mut failures = Vec::new();
    for (phase, cancel) in [("normal exit", false), ("cancellation", true)] {
        eprintln!("Process I/O [{phase}]: starting");
        if let Err(error) = check_process_io(cancel) {
            let failure = format!("[{phase}] {error}");
            eprintln!("Process I/O {failure}");
            failures.push(failure);
        } else {
            eprintln!("Process I/O [{phase}]: output and cleanup verified");
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(failures.join("; ")))
    }
}

fn check_process_io(cancel: bool) -> io::Result<()> {
    // Use a fresh workspace and job even if the other phase fails cleanup.
    let probe = Probe::create(Profile::create)?;
    let result = check_process_io_capture(&probe, cancel);
    let Probe {
        workspace, profile, ..
    } = probe;
    let cleanup = workspace.close();
    match &cleanup {
        Ok(()) => eprintln!("Process I/O: workspace cleanup verified"),
        Err(error) => eprintln!("Process I/O: workspace cleanup failed: {error}"),
    }
    let cleanup = cleanup.and_then(|()| profile.close());
    result.and(cleanup)
}

fn check_process_io_capture(probe: &Probe, cancel: bool) -> io::Result<()> {
    let (outcome, output, expected) = if cancel {
        let ready = probe.project.join("child-ready.txt");
        let combined = format!("{PROCESS_IO}\n{WAIT_FOR_CANCEL}");
        let (outcome, output) = probe.capture(
            &combined,
            &[("NXA_PROBE_READY", ready.as_os_str())],
            RunOptions {
                ready: Some(&ready),
                ..RunOptions::new(DEADLINE)
            },
        )?;
        if outcome == Outcome::Cancelled && fs::read(ready)? != b"ready" {
            return Err(io::Error::other("unexpected child readiness marker"));
        }
        (outcome, output, Outcome::Cancelled)
    } else {
        let (outcome, output) = probe.capture(PROCESS_IO, &[], RunOptions::new(DEADLINE))?;
        (outcome, output, Outcome::Exited(0))
    };
    if outcome != expected {
        return Err(io::Error::other(format!(
            "expected {expected:?}, got {outcome:?} (stdout: {} bytes, stderr: {} bytes)",
            output.stdout.total, output.stderr.total
        )));
    }
    check_captured_output(output)
}

fn check_captured_output(output: ProbeOutput) -> io::Result<()> {
    for (name, stream, marker) in [
        ("stdout", output.stdout, b"out:"),
        ("stderr", output.stderr, b"err:"),
    ] {
        let expected = marker.len() + 32 * 4096;
        if stream.total != expected || stream.bytes.len() != 1024 {
            return Err(io::Error::other(format!(
                "{name}: expected {expected} bytes read and 1024 retained, got {} read and {} retained",
                stream.total,
                stream.bytes.len()
            )));
        }
        if !stream
            .bytes
            .strip_prefix(marker)
            .is_some_and(|data| data.iter().all(|byte| *byte == 0))
        {
            return Err(io::Error::other(format!(
                "{name}: retained fixture content did not match"
            )));
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires native suspended-process and token validation"]
fn appcontainer_failed_admission_fixture() -> io::Result<()> {
    let probe = Probe::create(Profile::create)?;
    let other = Probe::create(Profile::create)?;
    let marker = probe.project.join("launch-marker.txt");
    let script = "[IO.File]::WriteAllText($env:NXA_PROBE_MARKER, 'started');";
    let env = [("NXA_PROBE_MARKER", marker.as_os_str())];
    let error = probe
        .run_with(
            script,
            &env,
            RunOptions {
                expected_profile: Some(&other.profile),
                ..RunOptions::new(DEADLINE)
            },
            None,
        )
        .expect_err("mismatched suspended process was admitted");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(!marker.try_exists()?, "rejected child executed its script");
    assert_eq!(probe.run(script, &env, DEADLINE, None)?, Outcome::Exited(0));
    assert_eq!(fs::read(&marker)?, b"started");
    eprintln!("Wrong AppContainer SID rejected before resume; subsequent positive control passed");
    other.close()?;
    probe.close()
}

struct Probe {
    workspace: Workspace,
    profile: Profile,
    project: PathBuf,
    local_app_data: OsString,
    windows: PathBuf,
    system: PathBuf,
    powershell: PathBuf,
    cmd: PathBuf,
}

impl Probe {
    fn create(profile: fn(&str) -> io::Result<Profile>) -> io::Result<Self> {
        let user = identity()?;
        // CreateProcessW needs this path for AppContainer profile setup. Do
        // not inherit the host environment or grant access to this directory.
        let local_app_data = std::env::var_os("LOCALAPPDATA")
            .filter(|path| Path::new(path).is_absolute() && Path::new(path).is_dir())
            .ok_or_else(|| {
                io::Error::other("AppContainer startup requires a valid LOCALAPPDATA")
            })?;
        let name = format!(
            "nxa.probe.{}.{:x}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("test clock is after the Unix epoch")
                .as_nanos()
        );
        let temp = std::env::temp_dir();
        win32::require_local_ntfs(&temp)?;
        let profile = profile(&name)?;
        let workspace = Workspace::create(&temp, &name, &user, &profile.sid_string()?)?;
        let project = workspace.0.join("workspace");
        let system = system_directory()?;
        let windows = windows_directory()?;
        let powershell = system.join(r"WindowsPowerShell\v1.0\powershell.exe");
        let cmd = system.join("cmd.exe");
        Ok(Self {
            workspace,
            profile,
            project,
            local_app_data,
            windows,
            system,
            powershell,
            cmd,
        })
    }

    fn run(
        &self,
        script: &str,
        extra_env: &[(&str, &OsStr)],
        deadline: Duration,
        ready: Option<&Path>,
    ) -> io::Result<Outcome> {
        self.run_with(
            script,
            extra_env,
            RunOptions {
                ready,
                ..RunOptions::new(deadline)
            },
            None,
        )
    }

    fn capture(
        &self,
        script: &str,
        extra_env: &[(&str, &OsStr)],
        options: RunOptions<'_>,
    ) -> io::Result<(Outcome, ProbeOutput)> {
        let (mut capture, child) = Capture::new()?;
        let outcome = self.run_with(script, extra_env, options, Some((&mut capture, child)))?;
        Ok((outcome, capture.into_output()))
    }

    fn run_with(
        &self,
        script: &str,
        extra_env: &[(&str, &OsStr)],
        options: RunOptions<'_>,
        capture: Option<(&mut Capture, win32::ChildStdio)>,
    ) -> io::Result<Outcome> {
        let mut env = vec![
            ("ComSpec", self.cmd.as_os_str()),
            ("LOCALAPPDATA", self.local_app_data.as_os_str()),
            ("NXA_PROBE_POWERSHELL", self.powershell.as_os_str()),
            ("NXA_PROBE_PROJECT", self.project.as_os_str()),
            ("PATH", self.system.as_os_str()),
            ("SystemRoot", self.windows.as_os_str()),
            ("TEMP", self.project.as_os_str()),
            ("TMP", self.project.as_os_str()),
            ("USERPROFILE", self.project.as_os_str()),
            ("WINDIR", self.windows.as_os_str()),
        ];
        env.extend_from_slice(extra_env);
        run(
            &self.profile,
            &self.powershell,
            &self.project,
            script,
            &env,
            options,
            capture,
        )
    }

    fn close(self) -> io::Result<()> {
        self.workspace.close()?;
        self.profile.close()
    }
}

struct Workspace(PathBuf);

impl Workspace {
    fn create(temp: &Path, name: &str, user: &str, app: &str) -> io::Result<Self> {
        let path = temp.join(name);
        let owner = format!("(A;OICI;FA;;;SY)(A;OICI;FA;;;{user})");
        // Grant traversal on the fixture root, not inherited access to
        // siblings. Only the newly created workspace gets modify rights and
        // an inheritable low-integrity label. No existing ACL is changed.
        win32::create_directory(&path, &format!("D:P{owner}(A;;0x1200a9;;;{app})"))?;
        let workspace = Self(path);
        let project = workspace.0.join("workspace");
        let private = workspace.0.join("private");
        win32::create_directory(
            &project,
            &format!("D:P{owner}(A;OICI;0x1301bf;;;{app})S:(ML;OICI;NW;;;LW)"),
        )?;
        win32::create_directory(&private, &format!("D:P{owner}"))?;
        fs::write(project.join("input.txt"), b"nxa build input")?;
        fs::write(private.join("keep.txt"), b"not a real secret")?;
        Ok(workspace)
    }

    fn close(mut self) -> io::Result<()> {
        fs::remove_dir_all(&self.0)?;
        self.0.clear();
        Ok(())
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty()
            && let Err(error) = fs::remove_dir_all(&self.0)
        {
            eprintln!("probe workspace cleanup could not be confirmed: {error}");
        }
    }
}

fn powershell_command_line(exe: &Path, script: &str) -> OsString {
    // The script is a compile-time fixture with no double quotes. OS paths
    // and the port are passed separately, never interpolated into script text.
    // The script is flattened onto one line, so a `#` line comment would
    // comment out everything after it; use block comments in these fixtures.
    assert!(!script.contains('"'));
    let mut command = OsString::from("\"");
    command.push(exe);
    command.push("\" -NoLogo -NoProfile -NonInteractive -Command \"");
    command.push(script.replace(['\r', '\n'], " "));
    command.push("\"");
    command
}
