//! Approval-gated creation only. There is no overwrite or patch fallback.

use super::*;
use nxa_core::Limits;
use nxa_windows::ntfs::StageCleanupError;

const TOOL: &str = "host_write";
const SCHEMA: &str = r#"{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"],"additionalProperties":false}"#;

/// Windows Beta file creation in the validated startup workspace.
pub fn windows_workspace_create_tool(root: &Path) -> Result<ToolRegistration, AgentError> {
    let roots = bind_roots(root, &profile()?, true)?;
    let spec = ToolSpec::new(
        ToolId::new(TOOL, M0_REVISION).expect("static tool identity"),
        "Create a new UTF-8 project file at a relative, slash-separated path. Parent directories must already exist and the last component must be ASCII. Requires approval. Existing entries, including aliases, are never overwritten.",
        SCHEMA,
    )?;
    Ok(ToolRegistration::mutation(Arc::new(ProjectCreate {
        roots,
        spec,
    })))
}

struct ProjectCreate {
    roots: Roots,
    spec: ToolSpec,
}

impl ToolPort for ProjectCreate {
    fn describe(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        let outcome = match self.run(call, context) {
            Ok(()) => outcome(
                ExecutionStatus::Succeeded,
                EffectState::KnownApplied,
                Evidence::HostObserved,
                "Created new project file.",
            ),
            Err(WriteError::Known(error)) => match error.category() {
                ErrorCategory::PermissionDenied => outcome(
                    ExecutionStatus::Denied,
                    EffectState::NotStarted,
                    Evidence::HostObserved,
                    error.message(),
                ),
                ErrorCategory::Cancelled => outcome(
                    ExecutionStatus::Cancelled,
                    EffectState::NotStarted,
                    Evidence::HostObserved,
                    error.message(),
                ),
                ErrorCategory::Timeout => outcome(
                    ExecutionStatus::TimedOut,
                    EffectState::NotStarted,
                    Evidence::HostObserved,
                    error.message(),
                ),
                _ => outcome(
                    ExecutionStatus::Failed,
                    EffectState::KnownNotApplied,
                    Evidence::HostObserved,
                    error.message(),
                ),
            },
            Err(WriteError::Cleanup) => outcome(
                ExecutionStatus::Failed,
                EffectState::Unknown,
                Evidence::Uncertain,
                "Destination was not published; staging cleanup could not be confirmed.",
            ),
        };
        outcome
            .enforce_budget(context.output_budget_bytes())
            .expect("valid output budget")
    }
}

impl ProjectCreate {
    fn run(&self, call: &ToolCall, context: &ToolContext) -> Result<(), WriteError> {
        context.check_active()?;
        let args =
            nxa_validation::parse_object(call.args().as_str(), Limits::M0_TEST_ARG_ASSEMBLY_BYTES)
                .map_err(|_| invalid_arguments())?;
        let object = args.as_object().ok_or_else(invalid_arguments)?;
        let path = object
            .get("path")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(invalid_arguments)?;
        let content = object
            .get("content")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(invalid_arguments)?;
        if object.len() != 2
            || path.starts_with('~')
            || path.contains('\\')
            || path.chars().any(char::is_control)
            || path.split('/').any(|part| matches!(part, "" | "." | ".."))
            || !path.rsplit('/').next().is_some_and(str::is_ascii)
        {
            return Err(invalid_arguments().into());
        }
        let path = Path::new(path);
        if call.tool() != self.spec.id()
            || context.session().is_none()
            || context.run() != Some(call.run())
            || context.deadline().is_none()
            || !nxa_permissions::file_scope_matches(context.scope().as_str(), path)
        {
            return Err(denied().into());
        }
        let project = self.roots.project.bind()?;
        let home = self.roots.home.bind()?;
        let mut blocked = None;
        let result = project.create_new_checked(path, content.as_bytes(), |actual, parent| {
            let check = || {
                let protection = Protection::capture(&project, &home, context)?;
                // Refuse short-name aliases and validate both the real parent
                // and the destination. ASCII leaf names avoid relying on a
                // guessed NTFS Unicode case mapping for absent protected files.
                if !starts_with(actual, path)
                    || !starts_with(path, actual)
                    || protection.blocks(actual, parent)
                {
                    return Err(denied());
                }
                context.check_active()
            };
            check().map_err(|error| {
                blocked = Some(error);
                io::ErrorKind::PermissionDenied.into()
            })
        });
        if let Err(error) = result {
            if error
                .get_ref()
                .is_some_and(|source| source.is::<StageCleanupError>())
            {
                return Err(WriteError::Cleanup);
            }
            return Err(blocked
                .unwrap_or_else(|| match error.kind() {
                    io::ErrorKind::AlreadyExists => super::error(
                        ErrorCategory::PermissionDenied,
                        "Destination already exists; Windows host_write only creates new files.",
                    ),
                    _ => file_error(error),
                })
                .into());
        }
        // Cancellation after publication does not roll back the new file.
        Ok(())
    }
}

enum WriteError {
    Known(AgentError),
    Cleanup,
}

impl From<AgentError> for WriteError {
    fn from(error: AgentError) -> Self {
        Self::Known(error)
    }
}

fn outcome(
    status: ExecutionStatus,
    effect: EffectState,
    evidence: Evidence,
    message: &str,
) -> ToolOutcome {
    ToolOutcome::new(status, effect, evidence, message, false)
        .expect("bounded file creation outcome")
}
