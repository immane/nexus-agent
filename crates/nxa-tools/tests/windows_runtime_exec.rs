//! Real Runtime and MXC, with a scripted offline provider and synthetic data.

use std::fs;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use nxa_core::tool::ToolAvailability;
use nxa_core::{
    ApprovalNotice, ApproveCommand, CallId, CancelCommand, CommandReply, DenyCommand, EffectState,
    EventPayload, Evidence, ExecutionStatus, Limits, RequestId, RunEvent, RunId, RunOutcome,
    SessionId, SubmitCommand, ToolCall, ToolContext, ToolOutcome, ToolPort, ToolRegistration,
    ToolSpec,
};
use nxa_fakes::{FakeProvider, candidate, stop_turn, tool_turn};
use nxa_runtime::{EventStreams, Policy, Runtime, RuntimeConfig};
use nxa_tools::windows_exec::fixture_runtime_host_exec;
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;

use super::windows_exec::{Fixture, HELD, offline_settings, reopen_lock};

const MARKER: &str = concat!(
    "$ErrorActionPreference='Stop';",
    "$p=Join-Path ([IO.Directory]::GetCurrentDirectory()) 'launched';",
    "$f=[IO.File]::Open($p,'CreateNew','Write','None');",
    "try {$f.WriteByte(42)} finally {$f.Dispose()};",
    "[Console]::Out.Write('approved: '+('x'*2048));exit 0"
);
const WAIT: Duration = Duration::from_secs(30);

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -RuntimeApproval"]
fn denied_approval_never_dispatches() -> io::Result<()> {
    exercise("runtime-denied", Decision::Deny)
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -RuntimeApproval"]
fn revoked_registration_invalidates_pending_approval() -> io::Result<()> {
    exercise("runtime-revoked", Decision::Revoke)
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -RuntimeApproval"]
fn approval_dispatches_only_the_bound_call_once() -> io::Result<()> {
    exercise("runtime-approved", Decision::Approve)
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -RuntimeApproval"]
fn cancellation_of_approved_run_reaches_active_mxc() -> io::Result<()> {
    exercise("runtime-cancelled", Decision::CancelActive)
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -RuntimeApproval"]
fn workspace_powershell_runs_without_approval_and_is_blocked_in_read_only() -> io::Result<()> {
    let fixture = Fixture::new("runtime-workspace")?;
    let fixed_call = fixture.call(MARKER);
    // The adapter independently expects the exact same scope used by strict
    // approval; only the desktop authorization policy changes.
    let strict = Policy::m0_test();
    let preview = strict.approval_preview(&fixed_call).unwrap();
    let registration = fixture_runtime_host_exec(
        fixture.paths()?,
        &offline_settings(),
        fixed_call.args().clone(),
        strict.approval_scope(&fixed_call).unwrap(),
    )
    .unwrap();
    let marker = fixture.checkout.join("launched");

    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()?
        .block_on(async {
            for read_only in [true, false] {
                let provider = Arc::new(FakeProvider::new(vec![
                    tool_turn(vec![candidate(
                        "item-0",
                        "provider-call",
                        "host_exec",
                        fixed_call.args().as_str(),
                    )]),
                    stop_turn("fixture done"),
                ]));
                let (runtime, mut events) = Runtime::try_new(
                    RuntimeConfig {
                        limits: Limits::m0_test(),
                        policy: Policy::windows_beta(),
                        has_approval_handler: true,
                    },
                    provider,
                    vec![ToolRegistration::process(registration.port().clone())],
                )
                .unwrap();
                let submit = runtime
                    .submit(
                        SubmitCommand::new(
                            request("submit"),
                            SessionId::new("runtime-mxc-workspace").unwrap(),
                            "Run the synthetic fixture.",
                            "m0-test",
                        )
                        .unwrap()
                        .with_read_only(read_only),
                    )
                    .await;
                assert_eq!(submit.reply(), CommandReply::Accepted);
                let run = submit.run().unwrap();
                let (outcome, terminal) =
                    await_result(&mut events, run, None, &preview, !read_only).await;
                assert_eq!(terminal, RunOutcome::Completed);
                if read_only {
                    assert_eq!(outcome.status(), ExecutionStatus::Denied, "{outcome:?}");
                    assert_eq!(outcome.effect(), EffectState::NotStarted);
                    assert!(!marker.try_exists()?);
                } else {
                    assert_eq!(outcome.status(), ExecutionStatus::Succeeded, "{outcome:?}");
                    assert_eq!(outcome.evidence(), Evidence::HostObserved);
                    assert_eq!(fs::read(&marker)?, [42]);
                }
                fixture.assert_no_requests()?;
            }
            Ok(())
        })
}

#[derive(Clone, Copy)]
enum Decision {
    Deny,
    Revoke,
    Approve,
    CancelActive,
}

impl Decision {
    fn launches(self) -> bool {
        matches!(self, Self::Approve | Self::CancelActive)
    }
}

// Revocation here models a host availability change while approval is
// pending. This observes Runtime and forwards dispatch unchanged; it does
// not turn the fixture into a production revocable registration.
struct ObservedPort {
    inner: Arc<dyn ToolPort + Send + Sync>,
    revoked: AtomicBool,
    entered: AtomicUsize,
    completed: mpsc::Sender<ToolOutcome>,
}

impl ToolPort for ObservedPort {
    fn describe(&self) -> ToolSpec {
        self.inner.describe()
    }

    fn availability(&self) -> ToolAvailability {
        if self.revoked.load(Ordering::Acquire) {
            ToolAvailability::Revoked
        } else {
            ToolAvailability::Revocable
        }
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        self.entered.fetch_add(1, Ordering::AcqRel);
        let outcome = self.inner.execute(call, context);
        self.completed.try_send(outcome.clone()).unwrap();
        outcome
    }
}

fn exercise(name: &str, decision: Decision) -> io::Result<()> {
    let fixture = Fixture::new(name)?;
    let script = if matches!(decision, Decision::CancelActive) {
        HELD
    } else {
        MARKER
    };
    let fixed_call = fixture.call(script);
    let policy = Policy::m0_test();
    let scope = policy.approval_scope(&fixed_call).unwrap();
    let preview = policy.approval_preview(&fixed_call).unwrap();
    let registration = fixture_runtime_host_exec(
        fixture.paths()?,
        &offline_settings(),
        fixed_call.args().clone(),
        scope.clone(),
    )
    .unwrap();
    let provider = Arc::new(FakeProvider::new(vec![
        tool_turn(vec![candidate(
            "item-0",
            "provider-call",
            "host_exec",
            fixed_call.args().as_str(),
        )]),
        stop_turn("fixture done"),
    ]));
    let (completed, mut completion) = mpsc::channel(1);
    let port = Arc::new(ObservedPort {
        inner: registration.port().clone(),
        revoked: AtomicBool::new(false),
        entered: AtomicUsize::new(0),
        completed,
    });
    let config = RuntimeConfig {
        limits: Limits {
            max_tool_output_bytes: 128,
            ..Limits::m0_test()
        },
        policy,
        has_approval_handler: true,
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()?
        .block_on(async {
            let (runtime, mut events) = Runtime::try_new(
                config,
                provider,
                vec![ToolRegistration::process(port.clone())],
            )
            .unwrap();
            let submit = runtime
                .submit(
                    SubmitCommand::new(
                        request("submit"),
                        SessionId::new("runtime-mxc-fixture").unwrap(),
                        "Run the synthetic fixture.",
                        "m0-test",
                    )
                    .unwrap(),
                )
                .await;
            assert_eq!(submit.reply(), CommandReply::Accepted);
            let run = submit.run().unwrap();
            let notice = await_approval(&mut events, run).await;
            assert_eq!(notice.args_preview.as_deref(), Some(preview.as_str()));
            assert_eq!(notice.scope_summary, scope.as_str());
            assert!(!notice.run_tool);
            assert!(notice.session_directory.is_none());
            assert_eq!(port.entered.load(Ordering::Acquire), 0);
            fixture.assert_no_requests()?;

            let approve = |tag| ApproveCommand {
                request: request(tag),
                run: run.clone(),
                call: notice.call.clone(),
                approval: notice.approval.clone(),
            };
            match decision {
                Decision::Deny => {
                    let reply = runtime
                        .deny(DenyCommand {
                            request: request("deny"),
                            run: run.clone(),
                            call: notice.call.clone(),
                            approval: notice.approval.clone(),
                        })
                        .await;
                    assert_eq!(reply.reply(), CommandReply::Accepted);
                }
                Decision::Revoke => {
                    port.revoked.store(true, Ordering::Release);
                    let reply = runtime.approve(approve("revoked")).await;
                    assert_eq!(reply.reply(), CommandReply::StaleOrUnknownTarget);
                }
                Decision::Approve | Decision::CancelActive => {
                    let wrong_call = runtime
                        .approve(ApproveCommand {
                            call: CallId::new("other-call").unwrap(),
                            ..approve("wrong-call")
                        })
                        .await;
                    assert_eq!(wrong_call.reply(), CommandReply::StaleOrUnknownTarget);
                    assert_eq!(port.entered.load(Ordering::Acquire), 0);
                    let approved = runtime.approve(approve("once")).await;
                    assert_eq!(approved.reply(), CommandReply::Accepted);
                    let duplicate = runtime.approve(approve("duplicate")).await;
                    assert_eq!(duplicate.reply(), CommandReply::StaleOrUnknownTarget);
                }
            }
            if matches!(decision, Decision::CancelActive) {
                timeout(WAIT, async {
                    while !fixture.checkout.join("ready").try_exists()? {
                        sleep(Duration::from_millis(20)).await;
                    }
                    Ok::<(), io::Error>(())
                })
                .await
                .expect("approved workload did not reach its active marker")?;
                let error = reopen_lock(&fixture.checkout).unwrap_err();
                assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
                let reply = runtime
                    .cancel(CancelCommand {
                        request: request("cancel"),
                        run: run.clone(),
                    })
                    .await;
                assert_eq!(reply.reply(), CommandReply::Accepted);
            }

            let (outcome, terminal) = await_result(
                &mut events,
                run,
                Some(&notice.call),
                &preview,
                decision.launches(),
            )
            .await;
            assert_eq!(
                port.entered.load(Ordering::Acquire),
                usize::from(decision.launches())
            );
            match decision {
                Decision::Deny | Decision::Revoke => {
                    assert_eq!(outcome.status(), ExecutionStatus::Denied);
                    assert_eq!(outcome.effect(), EffectState::NotStarted);
                    assert!(!fixture.checkout.join("launched").try_exists()?);
                    assert_eq!(terminal, RunOutcome::Completed);
                }
                Decision::Approve => {
                    assert_eq!(outcome.status(), ExecutionStatus::Succeeded, "{outcome:?}");
                    assert_eq!(outcome.evidence(), Evidence::HostObserved);
                    assert!(outcome.content().starts_with("approved: "));
                    assert!(outcome.is_truncated());
                    assert!(outcome.content().len() <= 128);
                    assert_eq!(fs::read(fixture.checkout.join("launched"))?, [42]);
                    assert_eq!(terminal, RunOutcome::Completed);
                }
                Decision::CancelActive => {
                    assert_eq!(terminal, RunOutcome::Cancelled);
                    assert_eq!(outcome.status(), ExecutionStatus::Cancelled);
                    assert_eq!(outcome.effect(), EffectState::Unknown);
                    // The terminal run event alone does not prove the
                    // quarantined worker has finished or cleanup succeeded.
                    let actual = timeout(WAIT, completion.recv())
                        .await
                        .expect("MXC worker did not return after cancellation")
                        .unwrap();
                    assert_eq!(actual.status(), ExecutionStatus::Cancelled, "{actual:?}");
                    assert_eq!(actual.effect(), EffectState::Unknown);
                    assert!(!fixture.checkout.join("late").try_exists()?);
                    drop(reopen_lock(&fixture.checkout)?);
                }
            }
            fixture.assert_no_requests()?;
            eprintln!("Windows Runtime/MXC approval: {name} passed");
            Ok(())
        })
}

async fn next_event(events: &mut EventStreams, run: &RunId) -> RunEvent {
    let event = timeout(WAIT, events.control.recv())
        .await
        .expect("no Runtime control event before test deadline")
        .expect("Runtime closed the control channel");
    assert_eq!(event.run(), run);
    event
}

async fn await_approval(events: &mut EventStreams, run: &RunId) -> ApprovalNotice {
    loop {
        match next_event(events, run).await.payload() {
            EventPayload::ApprovalRequired(notice) => return notice.clone(),
            EventPayload::ToolStarted(_) | EventPayload::ToolFinished(_) => {
                panic!("call did not wait for explicit approval")
            }
            EventPayload::RunFinished(finished) => {
                panic!("run ended before approval: {finished:?}")
            }
            _ => {}
        }
    }
}

async fn await_result(
    events: &mut EventStreams,
    run: &RunId,
    call: Option<&CallId>,
    preview: &str,
    launched: bool,
) -> (ToolOutcome, RunOutcome) {
    let mut started = None;
    let mut outcome = None;
    loop {
        match next_event(events, run).await.payload() {
            EventPayload::ApprovalRequired(_) => {
                panic!("unexpected approval while awaiting result")
            }
            EventPayload::ToolStarted(info) => {
                if let Some(call) = call {
                    assert_eq!(&info.call, call);
                }
                assert_eq!(info.tool.name(), "host_exec");
                assert_eq!(info.args_preview.as_deref(), Some(preview));
                assert!(started.replace(info.call.clone()).is_none());
            }
            EventPayload::ToolFinished(info) => {
                if let Some(call) = call.or(started.as_ref()) {
                    assert_eq!(&info.call, call);
                }
                assert!(outcome.replace(info.outcome.clone()).is_none());
            }
            EventPayload::RunFinished(finished) => {
                assert_eq!(started.is_some(), launched);
                return (outcome.expect("missing tool outcome"), finished.outcome());
            }
            _ => {}
        }
    }
}

fn request(id: &str) -> RequestId {
    RequestId::new(id).unwrap()
}
