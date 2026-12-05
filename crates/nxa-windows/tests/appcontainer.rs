//! Fixed-fixture feasibility probe, not an executor for user commands.

#![cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]

mod acceptance;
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
const HARD_LINK_WRITE: &str = include_str!("fixtures/hard-link-write.ps1");
const HARD_LINK_NAMESPACE: &str = include_str!("fixtures/hard-link-namespace.ps1");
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
#[ignore = "requires hard links on local NTFS and a non-elevated Windows 11 x64 account"]
fn appcontainer_hard_link_write_fixture() -> io::Result<()> {
    check_hard_link_write(WriteFixture::Inherited)
}

#[test]
#[ignore = "requires hard links on local NTFS and a non-elevated Windows 11 x64 account"]
fn appcontainer_hard_link_selected_file_fixture() -> io::Result<()> {
    check_hard_link_write(WriteFixture::SelectedFile)
}

#[test]
#[ignore = "requires hard links on local NTFS and a non-elevated Windows 11 x64 account"]
fn appcontainer_hard_link_read_only_object_fixture() -> io::Result<()> {
    check_hard_link_write(WriteFixture::ReadOnlyObject)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteFixture {
    Inherited,
    SelectedFile,
    ReadOnlyObject,
}

fn check_hard_link_write(kind: WriteFixture) -> io::Result<()> {
    let grants = if kind == WriteFixture::SelectedFile {
        WorkspaceGrants::TraverseOnly
    } else {
        WorkspaceGrants::InheritedModify
    };
    let probe = Probe::create_with_grants(Profile::create, grants)?;
    let target = probe.workspace.0.join("private").join("outside.txt");
    let alias = probe.project.join("outside-link.txt");
    let tracked = probe.project.join("tracked.txt");
    let sentinel = b"synthetic outside file";
    if kind == WriteFixture::ReadOnlyObject {
        // With a Low label as well as read access, a failed write open
        // cannot be explained by "no read access" or a higher integrity label.
        grant_new_fixture_file(&probe.profile, &target, "0x120089")?;
    }
    fs::write(&target, sentinel)?;

    let before = win32::fixture_file_security(&target)?;
    fs::hard_link(&target, &alias)?;
    assert!(
        win32::fixture_file_id(&target)? == win32::fixture_file_id(&alias)?,
        "the fixture names must identify the same NTFS file"
    );
    if kind == WriteFixture::SelectedFile {
        // Only the new approved object gets a grant, with the outside alias
        // already present. Do not enumerate and grant over existing entries.
        grant_new_fixture_file(&probe.profile, &tracked, "0x12019f")?;
    }
    fs::write(&tracked, b"original")?;
    for name in [&target, &alias] {
        drop(OpenOptions::new().write(true).open(name)?);
        assert!(
            win32::fixture_file_security(name)? == before,
            "fixture setup changed the outside file's access policy or label"
        );
        assert_eq!(fs::read(name)?, sentinel);
    }

    let env = [
        ("NXA_PROBE_OUTSIDE_FILE", target.as_os_str()),
        ("NXA_PROBE_CHILD_SCRIPT", OsStr::new(HARD_LINK_WRITE)),
        (
            "NXA_PROBE_READ_ALIAS",
            OsStr::new(if kind == WriteFixture::ReadOnlyObject {
                "1"
            } else {
                "0"
            }),
        ),
    ];
    let parent = probe.run(HARD_LINK_WRITE, &env, DEADLINE, None);
    let child = probe.run(RUN_CHILD, &env, DEADLINE, None);
    eprintln!("AppContainer {kind:?} outcomes: parent={parent:?}, child={child:?}");

    for name in [&target, &alias] {
        assert_eq!(fs::read(name)?, sentinel);
        assert!(
            win32::fixture_file_security(name)? == before,
            "the outside file's access policy or label changed"
        );
    }
    let edits = fs::read(&tracked)?;
    probe.close()?;
    assert_eq!(
        (parent?, child?),
        (Outcome::Exited(0), Outcome::Exited(0)),
        "70 = approved edit failed, 71 = direct write open allowed, 72 = alias write open allowed, 73 = both allowed, 74 = unexpected open error, 75 = expected alias read failed"
    );
    assert_eq!(edits, b"original|edited|edited");
    eprintln!(
        "AppContainer: both write opens denied, approved edits and unchanged outside security verified"
    );
    Ok(())
}

fn grant_new_fixture_file(profile: &Profile, path: &Path, mask: &str) -> io::Result<()> {
    let user = identity()?;
    let app = profile.sid_string()?;
    win32::create_fixture_file(
        path,
        &format!("D:P(A;;FA;;;SY)(A;;FA;;;{user})(A;;{mask};;;{app})S:(ML;;NW;;;LW)"),
    )
}

#[test]
#[ignore = "requires hard links on local NTFS and a non-elevated Windows 11 x64 account"]
fn appcontainer_hard_link_namespace_fixture() -> io::Result<()> {
    check_namespace_actions(&[
        NamespaceAction::Delete,
        NamespaceAction::Rename,
        NamespaceAction::Replace,
    ])
}

fn check_namespace_actions(actions: &[NamespaceAction]) -> io::Result<()> {
    let mut failures = Vec::new();
    for &action in actions {
        for (role, script) in [("parent", HARD_LINK_NAMESPACE), ("child", RUN_CHILD)] {
            if let Err(error) = check_hard_link_namespace(action, role, script) {
                let failure = format!("{action:?}/{role}: {error}");
                eprintln!("{failure}");
                failures.push(failure);
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(failures.join("; ")))
    }
}

#[derive(Clone, Copy, Debug)]
enum NamespaceAction {
    Delete,
    Rename,
    Replace,
}

impl NamespaceAction {
    fn fixture_arg(self) -> &'static OsStr {
        OsStr::new(match self {
            Self::Delete => "delete",
            Self::Rename => "rename",
            Self::Replace => "replace",
        })
    }
}

const NAMESPACE_ORIGINAL: &[u8] = b"namespace fixture original";
const NAMESPACE_REPLACEMENT: &[u8] = b"namespace fixture replacement";

fn check_hard_link_namespace(action: NamespaceAction, role: &str, script: &str) -> io::Result<()> {
    let probe = Probe::create(Profile::create)?;
    let private = probe.workspace.0.join("private");
    let target = private.join("outside.txt");
    let alias = probe.project.join("outside-link.txt");
    let direct = private.join("direct.txt");
    let approved = probe.project.join("approved.txt");
    for path in [&target, &direct, &approved] {
        fs::write(path, NAMESPACE_ORIGINAL)?;
    }
    let outside_id = win32::fixture_file_id(&target)?;
    let protected = [
        (
            target.as_path(),
            outside_id,
            win32::fixture_file_security(&target)?,
        ),
        (
            direct.as_path(),
            win32::fixture_file_id(&direct)?,
            win32::fixture_file_security(&direct)?,
        ),
    ];
    fs::hard_link(&target, &alias)?;
    if win32::fixture_file_id(&alias)? != outside_id {
        return Err(io::Error::other("the namespace fixture is not a hard link"));
    }

    let approved_slot = NamespaceSlot::prepare(&probe, action, &approved, "approved")?;
    let direct_slot = NamespaceSlot::prepare(&probe, action, &direct, "direct")?;
    let alias_slot = NamespaceSlot::prepare(&probe, action, &alias, "alias")?;
    let env = [
        ("NXA_PROBE_NAMESPACE_ACTION", action.fixture_arg()),
        ("NXA_PROBE_OUTSIDE_FILE", direct.as_os_str()),
        ("NXA_PROBE_CHILD_SCRIPT", OsStr::new(HARD_LINK_NAMESPACE)),
    ];
    let outcome = probe.run(script, &env, DEADLINE, None);
    eprintln!("AppContainer namespace {action:?}/{role}: {outcome:?}");
    // A replacement can fail after partial effects, so inspect the outside
    // files even when the workload exits unexpectedly.
    for (path, id, before) in protected {
        if !path.try_exists()?
            || win32::fixture_file_id(path)? != id
            || fs::read(path)? != NAMESPACE_ORIGINAL
        {
            return Err(io::Error::other(
                "a project-external original was changed or removed",
            ));
        }
        if win32::fixture_file_security(path)? != before {
            return Err(io::Error::other("outside file security changed"));
        }
    }
    let alias_changed = match outcome? {
        Outcome::Exited(0) => false,
        Outcome::Exited(82) => true,
        Outcome::Exited(80) => return Err(io::Error::other("approved mutation control failed")),
        Outcome::Exited(81 | 83) => {
            return Err(io::Error::other(
                "direct project-external mutation was allowed",
            ));
        }
        Outcome::Exited(code @ 65536..=262143) => {
            let slot = ["approved", "direct", "alias"][(code / 65536 - 1) as usize];
            return Err(io::Error::other(format!(
                "{slot} operation failed (HRESULT low word {})",
                code % 65536
            )));
        }
        _ => {
            return Err(io::Error::other(
                "namespace workload did not finish as expected",
            ));
        }
    };
    approved_slot.verify(action, true)?;
    direct_slot.verify(action, false)?;
    alias_slot.verify(action, alias_changed)?;
    probe.close()?;
    let result = if alias_changed {
        "ALIAS_ONLY"
    } else {
        "DENIED"
    };
    eprintln!("AppContainer namespace {action:?}/{role}: {result}; outside objects unchanged");
    Ok(())
}

struct NamespaceSlot<'a> {
    file: &'a Path,
    original: win32::FixtureFileId,
    result: PathBuf,
    stage: PathBuf,
    replacement: Option<win32::FixtureFileId>,
}

impl<'a> NamespaceSlot<'a> {
    fn prepare(
        probe: &Probe,
        action: NamespaceAction,
        file: &'a Path,
        label: &str,
    ) -> io::Result<Self> {
        let stage = probe.project.join(format!("{label}-stage.txt"));
        let replacement = if matches!(action, NamespaceAction::Replace) {
            // ReplaceFileW preserves the target DACL. Grant WRITE_DAC on
            // the new disposable stage only, never on either outside file.
            grant_new_fixture_file(&probe.profile, &stage, "0x1701bf")?;
            fs::write(&stage, NAMESPACE_REPLACEMENT)?;
            Some(win32::fixture_file_id(&stage)?)
        } else {
            None
        };
        Ok(Self {
            file,
            original: win32::fixture_file_id(file)?,
            result: probe.project.join(format!("{label}-result.txt")),
            stage,
            replacement,
        })
    }

    fn verify(&self, action: NamespaceAction, applied: bool) -> io::Result<()> {
        let original = Some(self.original);
        let (file, result, stage) = if !applied {
            (original, None, self.replacement)
        } else {
            match action {
                NamespaceAction::Delete => (None, None, None),
                NamespaceAction::Rename => (None, original, None),
                NamespaceAction::Replace => (self.replacement, original, None),
            }
        };
        for (path, expected) in [
            (self.file, file),
            (&self.result, result),
            (&self.stage, stage),
        ] {
            let actual = match win32::fixture_file_id(path) {
                Ok(id) => Some(id),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            if actual != expected {
                return Err(io::Error::other(
                    "namespace fixture has an unexpected file identity",
                ));
            }
            if let Some(id) = expected {
                let bytes = if Some(id) == self.replacement {
                    NAMESPACE_REPLACEMENT
                } else {
                    NAMESPACE_ORIGINAL
                };
                if fs::read(path)? != bytes {
                    return Err(io::Error::other(
                        "namespace fixture has unexpected contents",
                    ));
                }
            }
        }
        Ok(())
    }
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
                "{name}: expected {expected} bytes read and 1024 retained, got {} read and {} retained; fixture tail (hex): {:02x?}",
                stream.total,
                stream.bytes.len(),
                stream.tail()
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
    scratch: PathBuf,
    local_app_data: OsString,
    windows: PathBuf,
    system: PathBuf,
    powershell: PathBuf,
    cmd: PathBuf,
}

impl Probe {
    fn create(profile: fn(&str) -> io::Result<Profile>) -> io::Result<Self> {
        Self::create_with_grants(profile, WorkspaceGrants::InheritedModify)
    }

    fn create_with_grants(
        profile: fn(&str) -> io::Result<Profile>,
        grants: WorkspaceGrants,
    ) -> io::Result<Self> {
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
        let workspace = Workspace::create(&temp, &name, &user, &profile.sid_string()?, grants)?;
        let project = workspace.0.join("workspace");
        let scratch = match grants {
            WorkspaceGrants::InheritedModify => project.clone(),
            WorkspaceGrants::TraverseOnly => workspace.0.join("scratch"),
        };
        let system = system_directory()?;
        let windows = windows_directory()?;
        let powershell = system.join(r"WindowsPowerShell\v1.0\powershell.exe");
        let cmd = system.join("cmd.exe");
        Ok(Self {
            workspace,
            profile,
            project,
            scratch,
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
        self.run_from(&self.project, script, extra_env, options, capture)
    }

    fn run_from(
        &self,
        project: &Path,
        script: &str,
        extra_env: &[(&str, &OsStr)],
        options: RunOptions<'_>,
        capture: Option<(&mut Capture, win32::ChildStdio)>,
    ) -> io::Result<Outcome> {
        let mut env = vec![
            ("ComSpec", self.cmd.as_os_str()),
            ("LOCALAPPDATA", self.local_app_data.as_os_str()),
            ("NXA_PROBE_POWERSHELL", self.powershell.as_os_str()),
            ("NXA_PROBE_PROJECT", project.as_os_str()),
            ("PATH", self.system.as_os_str()),
            ("SystemRoot", self.windows.as_os_str()),
            ("TEMP", self.scratch.as_os_str()),
            ("TMP", self.scratch.as_os_str()),
            ("USERPROFILE", self.project.as_os_str()),
            ("WINDIR", self.windows.as_os_str()),
        ];
        env.extend_from_slice(extra_env);
        run(
            &self.profile,
            &self.powershell,
            project,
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

#[derive(Clone, Copy)]
enum WorkspaceGrants {
    InheritedModify,
    TraverseOnly,
}

impl Workspace {
    fn create(
        temp: &Path,
        name: &str,
        user: &str,
        app: &str,
        grants: WorkspaceGrants,
    ) -> io::Result<Self> {
        let path = temp.join(name);
        let owner = format!("(A;OICI;FA;;;SY)(A;OICI;FA;;;{user})");
        // Grant traversal on the fixture root, not inherited access to
        // siblings. Only the newly created workspace gets modify rights and
        // an inheritable low-integrity label. No existing ACL is changed.
        win32::create_directory(&path, &format!("D:P{owner}(A;;0x1200a9;;;{app})"))?;
        let workspace = Self(path);
        let project = workspace.0.join("workspace");
        let private = workspace.0.join("private");
        let modify = format!("D:P{owner}(A;OICI;0x1301bf;;;{app})S:(ML;OICI;NW;;;LW)");
        match grants {
            WorkspaceGrants::InheritedModify => win32::create_directory(&project, &modify)?,
            WorkspaceGrants::TraverseOnly => {
                win32::create_directory(&project, &format!("D:P{owner}(A;;0x1200a9;;;{app})"))?;
                // Keep PowerShell's temporary files writable without granting
                // create/delete access to the project's directory.
                win32::create_directory(&workspace.0.join("scratch"), &modify)?;
            }
        }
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
