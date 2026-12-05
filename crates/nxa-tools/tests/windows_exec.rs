use std::fs::{self, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use nxa_config::ToolsSettings;
use nxa_core::{
    ApprovedScope, CallId, CancellationToken, EffectState, ExecutionStatus, M0_REVISION,
    NormalizedArgs, RunId, ToolAccess, ToolCall, ToolContext, ToolId, ToolRegistration, TurnId,
};
use nxa_tools::windows_exec::{FixturePaths, fixture_host_exec};
use nxa_windows::mxc::InternalStaging;
use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;

pub(super) const HELD: &str = concat!(
    "$ErrorActionPreference = 'Stop';",
    "$d=[IO.Directory]::GetCurrentDirectory();",
    "$lock=[IO.File]::Open((Join-Path $d 'active.lock'),'CreateNew','Write','None');",
    "try { [IO.File]::WriteAllText((Join-Path $d 'ready'),'ready');",
    "Start-Sleep -Seconds 30;[IO.File]::WriteAllText((Join-Path $d 'late'),'late') }",
    "finally { $lock.Dispose() };exit 90"
);

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -HostExec"]
fn exact_grant_and_active_context_required_before_staging() -> io::Result<()> {
    let fixture = Fixture::new("exec-refused")?;
    let call = fixture.call("exit 90");
    let port = fixture.port(&call);
    assert_eq!(port.access(), ToolAccess::Process);
    assert_eq!(port.port().describe().id(), call.tool());
    let token = CancellationToken::new();
    let active = context(token.clone(), Instant::now() + Duration::from_secs(15));
    let expired = context(token.clone(), Instant::now());
    let no_scope = ToolContext::new(128, Duration::ZERO, false, ApprovedScope::new("").unwrap())
        .unwrap()
        .with_control(token.clone(), Instant::now() + Duration::from_secs(15));
    let changed = fixture.call("exit 91");
    for (candidate, ctx, expected) in [
        (&changed, &active, ExecutionStatus::Denied),
        (&call, &no_scope, ExecutionStatus::Denied),
        (&call, &expired, ExecutionStatus::TimedOut),
    ] {
        let result = port.port().execute(candidate, ctx);
        assert_eq!(result.status(), expected);
        assert_eq!(result.effect(), EffectState::NotStarted);
    }
    token.cancel();
    let result = port.port().execute(&call, &active);
    assert_eq!(result.status(), ExecutionStatus::Cancelled);
    assert_eq!(result.effect(), EffectState::NotStarted);
    fixture.assert_no_requests()?;
    eprintln!(
        "Windows host_exec fixture: mismatched call, missing scope, expiry and early cancel refused"
    );
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -HostExec"]
fn approved_call_launches_and_reports_bounded_output() -> io::Result<()> {
    let fixture = Fixture::new("exec-admitted")?;
    let staging = text(&fixture.app_data.join(r"nxa\mxc")).replace('\'', "''");
    let protected = [
        fixture.checkout.join(".env"),
        fixture.profile.join(".env.local"),
        fixture.profile.join(r".ssh\id_fixture"),
        fixture.profile.join(r".config\gh\hosts.yml"),
    ];
    let names = protected
        .iter()
        .map(|path| format!("'{}'", text(path).replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");
    let check_protection = format!(
        "foreach ($path in @({names})) {{\
          foreach ($access in @([IO.FileAccess]::Read,[IO.FileAccess]::Write)) {{\
            try {{$f=[IO.File]::Open($path,[IO.FileMode]::Open,$access,[IO.FileShare]::ReadWrite);\
                  $f.Dispose();exit 12}}\
            catch [UnauthorizedAccessException] {{}}\
          }}\
        }};"
    );
    let check_staging = format!(
        "$ErrorActionPreference='Stop';try {{[void][IO.Directory]::GetFiles('{staging}');exit 13}}\
         catch [UnauthorizedAccessException] {{}};"
    );
    let script = [
        check_staging.as_str(),
        check_protection.as_str(),
        concat!(
            "$d=[IO.Directory]::GetCurrentDirectory();",
            "[IO.File]::WriteAllText((Join-Path $d 'launched'), 'literal \"arg\" \\ marker');",
            "[Console]::Out.Write('fixture: ' + ('x' * 2048));exit 0"
        ),
    ]
    .concat();
    let call = fixture.call(&script);
    let port = fixture.port(&call);
    let active = context(
        CancellationToken::new(),
        Instant::now() + Duration::from_secs(20),
    );
    let result = port.port().execute(&call, &active);
    assert_eq!(
        result.status(),
        ExecutionStatus::Succeeded,
        "{}",
        result.content()
    );
    assert!(result.content().starts_with("fixture: "));
    assert!(result.is_truncated());
    assert!(result.content().len() <= 128);
    assert_eq!(
        fs::read(fixture.checkout.join("launched"))?,
        b"literal \"arg\" \\ marker"
    );
    for path in protected {
        assert_eq!(fs::read(path)?, b"synthetic");
    }
    assert_eq!(
        port.port().execute(&call, &active).status(),
        ExecutionStatus::Denied
    );
    fixture.assert_no_requests()?;
    eprintln!(
        "Windows host_exec fixture: known project/profile opens and staging listing denied; output bounded; no request left"
    );
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -PrivateStaging or -HostExec"]
fn nonzero_exit_removes_the_private_request() -> io::Result<()> {
    let fixture = Fixture::new("exec-nonzero")?;
    let call = fixture.call("exit 17");
    let port = fixture.port(&call);
    let active = context(
        CancellationToken::new(),
        Instant::now() + Duration::from_secs(20),
    );
    let result = port.port().execute(&call, &active);
    assert_eq!(
        result.status(),
        ExecutionStatus::Failed,
        "{}",
        result.content()
    );
    assert_eq!(result.evidence(), nxa_core::Evidence::HostObserved);
    fixture.assert_no_requests()?;
    eprintln!("Windows host_exec fixture: nonzero workload exit left no private request");
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -HostExec"]
fn live_context_cancellation_reaches_executor() -> io::Result<()> {
    let fixture = Fixture::new("exec-cancel")?;
    let call = fixture.call(HELD);
    let port = fixture.port(&call);
    let deadline = Instant::now() + Duration::from_secs(20);
    let token = CancellationToken::new();
    let active = context(token.clone(), deadline);
    let ready = fixture.checkout.join("ready");
    let (result, observed) = thread::scope(|scope| {
        let observer = scope.spawn(|| -> io::Result<bool> {
            while Instant::now() < deadline {
                if ready.try_exists()? {
                    let error = reopen_lock(&fixture.checkout).unwrap_err();
                    assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
                    token.cancel();
                    return Ok(true);
                }
                thread::sleep(Duration::from_millis(10));
            }
            Ok(false)
        });
        (
            port.port().execute(&call, &active),
            observer.join().unwrap(),
        )
    });
    assert!(observed?, "fixture never reached active state");
    assert_eq!(
        result.status(),
        ExecutionStatus::Cancelled,
        "{}",
        result.content()
    );
    assert_eq!(result.effect(), EffectState::Unknown);
    assert!(!fixture.checkout.join("late").try_exists()?);
    drop(reopen_lock(&fixture.checkout)?);
    fixture.assert_no_requests()?;
    eprintln!(
        "Windows host_exec fixture: live token cancelled launch and released the fixture lock"
    );
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -HostExec"]
fn live_deadline_stops_the_workload() -> io::Result<()> {
    let fixture = Fixture::new("exec-deadline")?;
    let call = fixture.call(HELD);
    let port = fixture.port(&call);
    let active = context(
        CancellationToken::new(),
        Instant::now() + Duration::from_secs(12),
    );
    let result = port.port().execute(&call, &active);
    assert_eq!(
        result.status(),
        ExecutionStatus::TimedOut,
        "{}",
        result.content()
    );
    assert_eq!(result.effect(), EffectState::Unknown);
    assert_eq!(fs::read(fixture.checkout.join("ready"))?, b"ready");
    assert!(!fixture.checkout.join("late").try_exists()?);
    drop(reopen_lock(&fixture.checkout)?);
    fixture.assert_no_requests()?;
    eprintln!(
        "Windows host_exec fixture: live deadline stopped launch and released the fixture lock"
    );
    Ok(())
}

pub(super) fn reopen_lock(checkout: &Path) -> io::Result<fs::File> {
    OpenOptions::new()
        .write(true)
        .share_mode(0)
        .open(checkout.join("active.lock"))
}

pub(super) struct Fixture {
    executor: PathBuf,
    app_data: PathBuf,
    pub(super) checkout: PathBuf,
    profile: PathBuf,
    program: String,
}

impl Fixture {
    pub(super) fn new(name: &str) -> io::Result<Self> {
        let root = PathBuf::from(input("NXA_MXC_PROBE_ROOT")).join(name);
        fs::create_dir(&root)?;
        let checkout = root.join("checkout");
        let app_data = root.join("application-data");
        let profile = root.join("profile");
        fs::create_dir(&checkout)?;
        fs::create_dir(&app_data)?;
        fs::create_dir(&profile)?;
        fs::create_dir(profile.join(".ssh"))?;
        fs::create_dir_all(profile.join(r".config\gh"))?;
        for path in [
            checkout.join(".env"),
            profile.join(".env.local"),
            profile.join(r".ssh\id_fixture"),
            profile.join(r".config\gh\hosts.yml"),
        ] {
            fs::write(path, b"synthetic")?;
        }
        Ok(Self {
            executor: PathBuf::from(input("NXA_MXC_PROBE_EXECUTOR")),
            app_data,
            checkout,
            profile,
            program: input("NXA_MXC_PROBE_POWERSHELL"),
        })
    }

    pub(super) fn call(&self, script: &str) -> ToolCall {
        let args = serde_json::json!({"argv": [
            self.program, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script
        ]});
        ToolCall::new(
            RunId::new("fixture-run").unwrap(),
            TurnId::new("fixture-turn").unwrap(),
            CallId::new("fixture-call").unwrap(),
            ToolId::new("host_exec", M0_REVISION).unwrap(),
            NormalizedArgs::new(args.to_string()).unwrap(),
        )
    }

    fn port(&self, call: &ToolCall) -> ToolRegistration {
        fixture_host_exec(
            self.paths().unwrap(),
            &offline_settings(),
            call.clone(),
            scope(),
        )
        .unwrap()
    }

    pub(super) fn paths(&self) -> io::Result<FixturePaths> {
        Ok(FixturePaths {
            executor: self.executor.clone(),
            staging: InternalStaging::open_fixture(&self.checkout, &self.app_data)?,
            checkout: text(&self.checkout),
            profile: self.profile.clone(),
            system_root: input("NXA_MXC_PROBE_WINDOWS"),
            local_app_data: input("NXA_MXC_PROBE_LOCALAPPDATA"),
            program: self.program.clone(),
            program_directory: input("NXA_MXC_PROBE_POWERSHELL_DIR"),
        })
    }

    pub(super) fn assert_no_requests(&self) -> io::Result<()> {
        assert!(
            fs::read_dir(self.app_data.join(r"nxa\mxc"))?
                .next()
                .is_none()
        );
        Ok(())
    }
}

pub(super) fn offline_settings() -> ToolsSettings {
    ToolsSettings {
        network_access: false,
        ..ToolsSettings::default()
    }
}

pub(super) fn scope() -> ApprovedScope {
    ApprovedScope::new("internal-fixture:one-exact-call").unwrap()
}

pub(super) fn context(token: CancellationToken, deadline: Instant) -> ToolContext {
    ToolContext::new(128, Duration::ZERO, false, scope())
        .unwrap()
        .with_control(token, deadline)
}

fn input(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("missing fixture input: {key}"))
}

fn text(path: &Path) -> String {
    path.to_str().expect("Unicode fixture path").to_owned()
}
