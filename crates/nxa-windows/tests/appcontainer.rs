//! Fixed-fixture feasibility probe, not an executor for user commands.

#![cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]

mod win32;

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use win32::{Outcome, Profile, identity, run, system_directory, windows_directory};

const CHECKS: &str = include_str!("fixtures/checks.ps1");
const BUILD: &str = include_str!("fixtures/build.ps1");
const CMD_BUILD: &str = include_str!("fixtures/cmd-build.ps1");
const WAIT_FOR_CANCEL: &str = include_str!("fixtures/wait-for-cancel.ps1");
const LAN_CONNECT: &str = include_str!("fixtures/lan-connect.ps1");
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
    let endpoint: SocketAddrV4 = std::env::var("NXA_PROBE_LAN_ENDPOINT")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|endpoint: &SocketAddrV4| endpoint.ip().is_private() && endpoint.port() != 0)
        .ok_or_else(|| {
            io::Error::other(
                "set NXA_PROBE_LAN_ENDPOINT to the private IPv4:port of your test listener",
            )
        })?;
    let online = Probe::create(Profile::with_private_network)?;
    let offline = Probe::create(Profile::create)?;
    let control =
        TcpStream::connect_timeout(&endpoint.into(), Duration::from_secs(3)).map_err(|error| {
            io::Error::other(format!("host could not reach the LAN fixture: {error}"))
        })?;
    if control.local_addr()?.ip() == std::net::IpAddr::V4(*endpoint.ip()) {
        return Err(io::Error::other(
            "the LAN fixture must be on a second device",
        ));
    }
    drop(control);

    let host = endpoint.ip().to_string();
    let port = endpoint.port().to_string();
    let env = [
        ("NXA_PROBE_LAN_HOST", OsStr::new(&host)),
        ("NXA_PROBE_LAN_PORT", OsStr::new(&port)),
    ];
    let first = online.run(LAN_CONNECT, &env, DEADLINE, None)?;
    if first != Outcome::Exited(0) {
        return Err(io::Error::other(format!(
            "LAN positive control did not connect: {first:?} (20 = timeout, 21 = access denied; no offline result)"
        )));
    }
    eprintln!("LAN capability: connected to the controlled listener");
    let denied = offline.run(LAN_CONNECT, &env, DEADLINE, None)?;
    let second = online.run(LAN_CONNECT, &env, DEADLINE, None)?;
    assert_eq!(
        second,
        Outcome::Exited(0),
        "LAN positive recheck failed around offline result {denied:?}"
    );
    assert!(
        matches!(denied, Outcome::Exited(20 | 21)),
        "expected timeout or access denial with no capability; got {denied:?}"
    );
    eprintln!("No network capability: connection denied; LAN positive recheck passed");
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
            deadline,
            ready,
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
