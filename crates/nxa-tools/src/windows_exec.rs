//! Opt-in Windows ToolPort for a fixed internal acceptance call.

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nxa_config::ToolsSettings;
use nxa_core::{
    AgentError, ApprovedScope, EffectState, ErrorCategory, Evidence, ExecutionStatus,
    HOST_EXEC_OUTPUT_LIMIT, M0_REVISION, NormalizedArgs, RetryGuidance, ToolCall, ToolContext,
    ToolId, ToolOutcome, ToolPort, ToolRegistration, ToolSpec,
};
use nxa_permissions::{HOME_CREDENTIAL_PATHS, ROOT_ENV_PATHS};
use nxa_windows::mxc::{
    InternalCompletion, InternalFailure, InternalProtection, InternalStaging, NetworkPolicy,
    ProcessRequest, run_internal,
};
use serde_json::Value;

#[cfg(feature = "windows-exec-beta")]
mod beta;
#[cfg(feature = "windows-exec-beta")]
pub use beta::WindowsBetaExec;

const SCHEMA: &str = r#"{"type":"object","properties":{"argv":{"type":"array","items":{"type":"string","minLength":1},"minItems":1}},"required":["argv"],"additionalProperties":false}"#;

/// Host-selected fixture locations and the checkout-bound private request
/// store. The host selects a trusted MXC installation; the native launcher
/// checks and holds the pinned executable before use.
pub struct FixturePaths {
    pub executor: PathBuf,
    pub staging: InternalStaging,
    pub checkout: String,
    pub profile: PathBuf,
    pub system_root: String,
    pub local_app_data: String,
    pub program: String,
    pub program_directory: String,
}

/// Register one host-selected test call only. Matching this fixture witness
/// is not the runtime's approval mechanism; no frontend should call this.
pub fn fixture_host_exec(
    paths: FixturePaths,
    settings: &ToolsSettings,
    expected_call: ToolCall,
    expected_scope: ApprovedScope,
) -> Result<ToolRegistration, AgentError> {
    fixture_registration(
        paths,
        settings,
        FixtureCall::Exact(expected_call),
        expected_scope,
    )
}

/// Native acceptance only. The host fixes the argument bytes and expected
/// policy scope, but Runtime assigns and checks the run/turn/call identities.
/// Neither the fixture witness nor registration grants execution authority.
#[doc(hidden)]
pub fn fixture_runtime_host_exec(
    paths: FixturePaths,
    settings: &ToolsSettings,
    expected_args: NormalizedArgs,
    expected_scope: ApprovedScope,
) -> Result<ToolRegistration, AgentError> {
    fixture_registration(
        paths,
        settings,
        FixtureCall::Runtime(expected_args),
        expected_scope,
    )
}

enum FixtureCall {
    Exact(ToolCall),
    Runtime(NormalizedArgs),
}

fn fixture_registration(
    paths: FixturePaths,
    settings: &ToolsSettings,
    expected_call: FixtureCall,
    expected_scope: ApprovedScope,
) -> Result<ToolRegistration, AgentError> {
    let id = ToolId::new("host_exec", M0_REVISION).expect("static tool identity");
    let spec = ToolSpec::new(id, "Internal Windows MXC command fixture.", SCHEMA)?;
    // Snapshot the operator's effective setting at registration. A model
    // argument cannot request network access or change the selected backend.
    let network = if settings.network_access {
        NetworkPolicy::PublicAndHostLoopback
    } else {
        NetworkPolicy::Offline
    };
    let home_names: Vec<_> = ROOT_ENV_PATHS
        .iter()
        .chain(HOME_CREDENTIAL_PATHS)
        .copied()
        .collect();
    let protection = InternalProtection::bind(
        std::path::Path::new(&paths.checkout),
        &paths.profile,
        ROOT_ENV_PATHS,
        &home_names,
    )
    .map_err(|_| {
        AgentError::new(
            ErrorCategory::PermissionDenied,
            "Windows command protection roots cannot be bound",
            RetryGuidance::DoNotRetry,
        )
        .expect("static error")
    })?;
    Ok(ToolRegistration::process(Arc::new(FixtureExec {
        paths,
        protection,
        network,
        expected_call,
        expected_scope,
        used: AtomicBool::new(false),
        spec,
    })))
}

struct FixtureExec {
    paths: FixturePaths,
    protection: InternalProtection,
    network: NetworkPolicy,
    expected_call: FixtureCall,
    expected_scope: ApprovedScope,
    used: AtomicBool,
    spec: ToolSpec,
}

impl ToolPort for FixtureExec {
    fn describe(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        self.run(call, context)
            .enforce_budget(context.output_budget_bytes())
            .expect("valid fixture output budget")
    }
}

impl FixtureExec {
    fn run(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        use ExecutionStatus::{Cancelled, Denied, TimedOut};

        let matches_call = match &self.expected_call {
            FixtureCall::Exact(expected) => call == expected,
            FixtureCall::Runtime(expected) => call.args() == expected,
        };
        if context.scope().as_str().is_empty()
            || context.scope() != &self.expected_scope
            || !matches_call
            || call.tool() != self.spec.id()
        {
            return not_started(Denied, "call does not match the internal fixture grant");
        }
        if context.is_cancelled() {
            return not_started(Cancelled, "command cancelled before launch");
        }
        let Some(deadline) = context.deadline() else {
            return not_started(Denied, "fixture requires a live host deadline");
        };
        if context.check_active().is_err() {
            let status = if context.is_cancelled() {
                Cancelled
            } else {
                TimedOut
            };
            return not_started(status, "command no longer active before launch");
        }
        let Ok(value) = serde_json::from_str::<Value>(call.args().as_str()) else {
            return not_started(Denied, "invalid fixture argv");
        };
        let Some(argv) = parse_argv(&value) else {
            return not_started(Denied, "invalid fixture argv");
        };
        let Some((&executable, arguments)) = argv.split_first() else {
            return not_started(Denied, "missing fixture program");
        };
        if executable != self.paths.program {
            return not_started(
                Denied,
                "fixture program does not match the selected executable",
            );
        }
        if self.used.swap(true, Ordering::AcqRel) {
            return not_started(Denied, "fixture launch has already been attempted");
        }
        let request = ProcessRequest {
            executable,
            arguments,
            checkout: &self.paths.checkout,
            system_root: &self.paths.system_root,
            local_app_data: &self.paths.local_app_data,
            read_only_paths: &[&self.paths.program_directory],
            denied_paths: &[],
            network: self.network,
            timeout_ms: NonZeroU32::new(60_000).unwrap(),
        };
        launch_outcome(
            run_internal(
                &self.paths.executor,
                &self.paths.staging,
                &self.protection,
                &request,
                HOST_EXEC_OUTPUT_LIMIT,
                deadline,
                || context.is_cancelled(),
            ),
            "MXC could not admit the fixture policy",
        )
    }
}

fn launch_outcome(
    result: Result<nxa_windows::mxc::InternalOutput, InternalFailure>,
    refusal: &'static str,
) -> ToolOutcome {
    use ExecutionStatus::{Cancelled, Denied, Failed, Succeeded, TimedOut};
    use InternalFailure::{
        CancelledBeforeLaunch, CleanupUnconfirmed, DeadlineBeforeLaunch, Refused, Unconfirmed,
    };

    match result {
        Ok(output) => match output.completion {
            InternalCompletion::Exited { success } => ToolOutcome::from_bounded_content(
                if success { Succeeded } else { Failed },
                EffectState::Unknown,
                Evidence::HostObserved,
                String::from_utf8_lossy(&output.stdout).into_owned(),
                false,
            )
            .expect("bounded executor output"),
            InternalCompletion::Cancelled => {
                uncertain(Cancelled, "command cancelled; effects may have occurred")
            }
            InternalCompletion::Deadline => uncertain(
                TimedOut,
                "command deadline exceeded; effects may have occurred",
            ),
        },
        Err(CancelledBeforeLaunch) => not_started(Cancelled, "command cancelled before launch"),
        Err(DeadlineBeforeLaunch) => {
            not_started(TimedOut, "command deadline exceeded before launch")
        }
        Err(Refused) => not_started(Denied, refusal),
        Err(CleanupUnconfirmed {
            launch_attempted: false,
        }) => not_started(Failed, "private MXC request cleanup could not be confirmed"),
        Err(CleanupUnconfirmed {
            launch_attempted: true,
        }) => uncertain(Failed, "private MXC request cleanup could not be confirmed"),
        Err(Unconfirmed) => uncertain(Failed, "command outcome or cleanup could not be confirmed"),
    }
}

fn parse_argv(value: &Value) -> Option<Vec<&str>> {
    let object = value.as_object()?;
    if object.len() != 1 {
        return None;
    }
    object
        .get("argv")?
        .as_array()?
        .iter()
        .map(|argument| {
            argument
                .as_str()
                .filter(|text| !text.is_empty() && !text.contains('\0'))
        })
        .collect()
}

fn not_started(status: ExecutionStatus, message: &'static str) -> ToolOutcome {
    ToolOutcome::new(
        status,
        EffectState::NotStarted,
        Evidence::HostObserved,
        message,
        false,
    )
    .expect("static outcome")
}

fn uncertain(status: ExecutionStatus, message: &'static str) -> ToolOutcome {
    ToolOutcome::new(
        status,
        EffectState::Unknown,
        Evidence::Uncertain,
        message,
        false,
    )
    .expect("static outcome")
}
