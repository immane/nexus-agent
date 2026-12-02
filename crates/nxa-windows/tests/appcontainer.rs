//! Fixed-fixture feasibility probe, not an executor for user commands.

#![cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]

mod win32;

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use win32::{Outcome, Profile, identity, run, system_directory, windows_directory};

const CHECKS: &str = include_str!("fixtures/checks.ps1");
const BUILD: &str = include_str!("fixtures/build.ps1");
const CMD_BUILD: &str = include_str!("fixtures/cmd-build.ps1");
const WAIT_FOR_CANCEL: &str = include_str!("fixtures/wait-for-cancel.ps1");
const DEADLINE: Duration = Duration::from_secs(30);

#[test]
#[ignore = "requires a non-elevated Windows 11 x64 account and a local NTFS temp directory"]
fn appcontainer_fixed_fixture() -> io::Result<()> {
    let user = identity()?;
    // CreateProcessW looks up LOCALAPPDATA in the supplied environment to
    // initialize the AppContainer's per-user profile. Pass that one Windows
    // profile path, not the host environment or any extra filesystem grants.
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .filter(|path| Path::new(path).is_absolute() && Path::new(path).is_dir())
        .ok_or_else(|| io::Error::other("AppContainer startup requires a valid LOCALAPPDATA"))?;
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
    let profile = Profile::create(&name)?;
    let workspace = Workspace::create(&temp, &name, &user, &profile.sid_string()?)?;

    // Check that the same endpoint is usable without isolation and keep the
    // listener open throughout the fixture. No external connection is made.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let endpoint = listener.local_addr()?;
    let control = TcpStream::connect_timeout(&endpoint, Duration::from_secs(2))?;
    listener.accept()?;
    drop(control);

    let system = system_directory()?;
    let windows = windows_directory()?;
    let powershell = system
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    let cmd = system.join("cmd.exe");
    let project = workspace.0.join("workspace");
    let private = workspace.0.join("private");
    let ready = project.join("child-ready.txt");
    let port = endpoint.port().to_string();
    let env = [
        ("ComSpec", cmd.as_os_str()),
        ("LOCALAPPDATA", local_app_data.as_os_str()),
        ("NXA_PROBE_CHECKS", OsStr::new(CHECKS)),
        ("NXA_PROBE_PORT", OsStr::new(&port)),
        ("NXA_PROBE_POWERSHELL", powershell.as_os_str()),
        ("NXA_PROBE_PRIVATE", private.as_os_str()),
        ("NXA_PROBE_PROJECT", project.as_os_str()),
        ("NXA_PROBE_READY", ready.as_os_str()),
        ("PATH", system.as_os_str()),
        ("SystemRoot", windows.as_os_str()),
        ("TEMP", project.as_os_str()),
        ("TMP", project.as_os_str()),
        ("USERPROFILE", project.as_os_str()),
        ("WINDIR", windows.as_os_str()),
    ];

    let build = run(&profile, &powershell, &project, BUILD, &env, DEADLINE, None)?;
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

    let outcome = run(
        &profile,
        &powershell,
        &project,
        WAIT_FOR_CANCEL,
        &env,
        DEADLINE,
        Some(&ready),
    )?;
    assert_eq!(outcome, Outcome::Cancelled);
    assert_eq!(fs::read(&ready)?, b"ready");
    assert_eq!(
        run(
            &profile,
            &powershell,
            &project,
            "Start-Sleep -Seconds 120",
            &env,
            Duration::from_secs(2),
            None,
        )?,
        Outcome::TimedOut,
    );
    eprintln!("AppContainer job: cancellation and timeout checks passed");

    // Keep the native build separate so a cmd.exe compatibility failure does
    // not hide whether the preceding PowerShell isolation checks passed.
    match run(
        &profile,
        &powershell,
        &project,
        CMD_BUILD,
        &env,
        DEADLINE,
        None,
    )? {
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
    workspace.close()?;
    profile.close()?;
    Ok(())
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
