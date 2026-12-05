use std::io;
use std::path::Path;

use nxa_windows::mxc::beta::BetaCommand;

use crate::windows_beta_args::{POWERSHELL_OPTIONS, validate};

use super::*;

/// The production ToolPort for one host-bound Windows Beta checkout. It
/// does not use the fixture witness; Runtime selects the authority policy.
pub struct WindowsBetaExec {
    command: BetaCommand,
    network: NetworkPolicy,
    spec: ToolSpec,
}

impl WindowsBetaExec {
    pub fn open(checkout: &Path, settings: &ToolsSettings) -> io::Result<Arc<Self>> {
        settings
            .validate()
            .map_err(|_| io::Error::other("invalid Windows Beta tool settings"))?;
        let protected_profile: Vec<_> = ROOT_ENV_PATHS
            .iter()
            .chain(HOME_CREDENTIAL_PATHS)
            .copied()
            .collect();
        let command = BetaCommand::open(checkout, ROOT_ENV_PATHS, &protected_profile)?;
        let spec = ToolSpec::new(
            ToolId::new("host_exec", M0_REVISION).expect("static tool identity"),
            format!(
                "Run a Windows Beta command in the selected project through MXC. \
                 Pass argv beginning with {} followed in order by {}, then exactly one script \
                 string without control characters. MXC uses path-based isolation; NTFS hard \
                 links are not isolated by object.",
                command.program(),
                POWERSHELL_OPTIONS.join(", ")
            ),
            SCHEMA,
        )
        .map_err(|_| io::Error::other("cannot describe Windows Beta command"))?;
        Ok(Arc::new(Self {
            command,
            network: if settings.network_access {
                NetworkPolicy::PublicAndHostLoopback
            } else {
                NetworkPolicy::Offline
            },
            spec,
        }))
    }

    pub fn registration(self: &Arc<Self>) -> ToolRegistration {
        let port: Arc<dyn ToolPort + Send + Sync> = self.clone();
        ToolRegistration::process(port)
    }

    fn run(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        use ExecutionStatus::{Cancelled, Denied, TimedOut};

        if call.tool() != self.spec.id()
            || context.session().is_none()
            || context.run() != Some(call.run())
        {
            return not_started(Denied, "Windows Beta command requires a Runtime-bound call");
        }
        let Some(deadline) = context.deadline() else {
            return not_started(Denied, "Windows Beta command requires a live deadline");
        };
        if context.is_cancelled() {
            return not_started(Cancelled, "command cancelled before launch");
        }
        if context.check_active().is_err() {
            let status = if context.is_cancelled() {
                Cancelled
            } else {
                TimedOut
            };
            return not_started(status, "command no longer active before launch");
        }
        let Ok(args) = serde_json::from_str::<Value>(call.args().as_str()) else {
            return not_started(Denied, "invalid Windows Beta command arguments");
        };
        let Some(arguments) = validate(&args, self.command.program(), context.scope().as_str())
        else {
            return not_started(
                Denied,
                "Windows Beta command does not match its authorized scope",
            );
        };
        launch_outcome(
            self.command.run(
                &arguments,
                self.network,
                HOST_EXEC_OUTPUT_LIMIT,
                deadline,
                || context.is_cancelled(),
            ),
            "MXC could not admit the Windows Beta command policy",
        )
    }
}

impl ToolPort for WindowsBetaExec {
    fn describe(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        self.run(call, context)
            .enforce_budget(context.output_budget_bytes())
            .expect("valid Runtime output budget")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nxa_core::{CallId, RunId, TurnId};
    use nxa_runtime::Policy;

    #[test]
    fn windows_invocation_uses_the_existing_exact_runtime_scope() {
        let image = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
        let script = "Write-Output 'synthetic'";
        let args = serde_json::json!({
            "argv": [image, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script],
        });
        let call = ToolCall::new(
            RunId::new("fixture-run").unwrap(),
            TurnId::new("fixture-turn").unwrap(),
            CallId::new("fixture-call").unwrap(),
            ToolId::new("host_exec", M0_REVISION).unwrap(),
            NormalizedArgs::new(args.to_string()).unwrap(),
        );
        let scope = Policy::m0_test().approval_scope(&call).unwrap();
        assert!(validate(&args, image, scope.as_str()).is_some());
        let automatic = Policy::windows_beta()
            .authorize_with_directories(&call, &[], nxa_core::ToolAccess::Process)
            .unwrap();
        assert_eq!(automatic, scope);
        assert!(validate(&args, image, automatic.as_str()).is_some());
    }
}
