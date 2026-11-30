//! Declarative command tools; manifests never execute during registration.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use nexus_core::{
    AgentError, EffectState, ErrorCategory, Evidence, ExecutionStatus, RetryGuidance, ToolCall,
    ToolContext, ToolId, ToolOutcome, ToolPort, ToolRegistration, ToolSpec, ids::M0_REVISION,
};
use serde_json::{Value, json};

use crate::SandboxedExecutor;

const MAX_MANIFEST_BYTES: usize = 16 * 1024;

fn invalid() -> AgentError {
    AgentError::new(
        ErrorCategory::InvalidInput,
        "invalid command plugin manifest or arguments",
        RetryGuidance::DoNotRetry,
    )
    .expect("static message")
}

fn name(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| {
        !s.is_empty()
            && s.len() <= 24
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

enum Arg {
    Literal(String),
    Input(String),
}

struct CommandTool {
    spec: ToolSpec,
    argv: Vec<Arg>,
}

pub struct Manifest {
    pub id: String,
    tools: Vec<CommandTool>,
}

impl Manifest {
    pub fn parse(value: &Value) -> Result<Self, AgentError> {
        if value.to_string().len() > MAX_MANIFEST_BYTES {
            return Err(invalid());
        }
        let parse = || {
            if value.as_object()?.len() != 3 || value["version"].as_u64()? != 1 {
                return None;
            }
            let id = name(&value["id"])?;
            let entries = value["tools"].as_array()?;
            if !(1..=8).contains(&entries.len()) {
                return None;
            }
            let mut tools: Vec<CommandTool> = Vec::with_capacity(entries.len());
            for entry in entries {
                if entry.as_object()?.len() != 3 {
                    return None;
                }
                let tool = name(&entry["name"])?;
                let id = ToolId::new(format!("plugin_{id}_{tool}"), M0_REVISION).ok()?;
                if tools.iter().any(|tool| tool.spec.id() == &id) {
                    return None;
                }
                let description = entry["description"].as_str()?;
                if description.chars().any(char::is_control) {
                    return None;
                }
                let parts = entry["argv"].as_array()?;
                if !(1..=16).contains(&parts.len()) || !Path::new(parts[0].as_str()?).is_absolute()
                {
                    return None;
                }
                let mut argv = Vec::with_capacity(parts.len());
                let mut fields = serde_json::Map::new();
                for part in parts {
                    if let Some(text) = part.as_str() {
                        if text.is_empty() || text.len() > 256 || text.chars().any(char::is_control)
                        {
                            return None;
                        }
                        argv.push(Arg::Literal(text.to_owned()));
                    } else {
                        if part.as_object()?.len() != 1 {
                            return None;
                        }
                        let key = name(&part["arg"])?;
                        fields.insert(key.to_owned(), json!({"type":"string"}));
                        argv.push(Arg::Input(key.to_owned()));
                    }
                }
                let required: Vec<_> = fields.keys().collect();
                let schema = json!({"type":"object","properties":fields,"required":required,"additionalProperties":false});
                tools.push(CommandTool {
                    spec: ToolSpec::new(id, description, schema.to_string()).ok()?,
                    argv,
                });
            }
            Some(Self {
                id: id.to_owned(),
                tools,
            })
        };
        parse().ok_or_else(invalid)
    }

    pub fn register(
        self,
        executor: Arc<SandboxedExecutor>,
        enabled: Arc<AtomicBool>,
    ) -> impl Iterator<Item = ToolRegistration> {
        self.tools.into_iter().map(move |tool| {
            ToolRegistration::process(Arc::new(PluginTool {
                tool,
                executor: executor.clone(),
                enabled: enabled.clone(),
            }))
        })
    }
}

struct PluginTool {
    tool: CommandTool,
    executor: Arc<SandboxedExecutor>,
    enabled: Arc<AtomicBool>,
}

impl CommandTool {
    fn with_argv<R>(
        &self,
        call: &ToolCall,
        f: impl FnOnce(&[&str], String) -> R,
    ) -> Result<R, AgentError> {
        let args: Value = serde_json::from_str(call.args().as_str()).map_err(|_| invalid())?;
        let mut argv = Vec::with_capacity(self.argv.len());
        for arg in &self.argv {
            argv.push(match arg {
                Arg::Literal(value) => value,
                Arg::Input(key) => args[key]
                    .as_str()
                    .filter(|value| {
                        !value.is_empty()
                            && !value.starts_with('-')
                            && !value.chars().any(char::is_control)
                    })
                    .ok_or_else(invalid)?,
            });
        }
        let preview = serde_json::to_string(&argv).map_err(|_| invalid())?;
        // Refuse commands that cannot be shown in full for exact-call approval.
        if preview.len() > nexus_core::commands::MAX_SUMMARY_BYTES
            || preview
                .chars()
                .any(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        {
            return Err(invalid());
        }
        Ok(f(&argv, preview))
    }
}

impl ToolPort for PluginTool {
    fn describe(&self) -> ToolSpec {
        self.tool.spec.clone()
    }

    fn approval_preview(&self, call: &ToolCall) -> Result<Option<String>, AgentError> {
        self.tool.with_argv(call, |_, preview| Some(preview))
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        self.tool
            .with_argv(call, |argv, _| {
                self.executor
                    .execute_argv(argv, context, || self.enabled.load(Ordering::Acquire))
            })
            .unwrap_or_else(|_| {
                ToolOutcome::new(
                    ExecutionStatus::Denied,
                    EffectState::NotStarted,
                    Evidence::HostObserved,
                    "invalid command plugin arguments",
                    false,
                )
                .expect("static outcome")
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_core::{CallId, NormalizedArgs, RunId, TurnId};

    #[test]
    fn manifest_builds_bounded_positional_tools_without_shell_expansion() {
        let manifest = Manifest::parse(&json!({
            "version": 1, "id": "example", "tools": [
                {"name":"fixed", "description":" fixed", "argv":["/bin/echo", "hello"]},
                {"name":"echo", "description":" echo", "argv":["/bin/echo", {"arg":"text"}]}
            ]
        }))
        .unwrap();
        let echo = &manifest.tools[1];
        assert_eq!(echo.spec.id().name(), "plugin_example_echo");
        let call = |text: &str| {
            ToolCall::new(
                RunId::new("run").unwrap(),
                TurnId::new("turn").unwrap(),
                CallId::new("test").unwrap(),
                echo.spec.id().clone(),
                NormalizedArgs::new(json!({"text":text}).to_string()).unwrap(),
            )
        };
        let literal = "hello ; $(test)";
        echo.with_argv(&call(literal), |argv, preview| {
            assert_eq!(argv, ["/bin/echo", literal]);
            assert_eq!(serde_json::from_str::<Vec<String>>(&preview).unwrap(), argv);
        })
        .unwrap();
        assert!(echo.with_argv(&call("--option"), |_, _| ()).is_err());
        assert!(echo.with_argv(&call(&"x".repeat(1024)), |_, _| ()).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn registered_tool_runs_in_the_existing_sandbox_and_respects_revocation() {
        use nexus_core::ApprovedScope;
        let manifest = Manifest::parse(&json!({"version":1,"id":"fixture","tools":[
            {"name":"echo","description":"Echo input","argv":["/bin/echo",{"arg":"text"}]}
        ]}))
        .unwrap();
        let executor = Arc::new(
            SandboxedExecutor::with_root(Path::new(env!("CARGO_MANIFEST_DIR")))
                .unwrap()
                .with_network_access(false),
        );
        let enabled = Arc::new(AtomicBool::new(true));
        let registration = manifest.register(executor, enabled.clone()).next().unwrap();
        let port = registration.port();
        let call = ToolCall::new(
            RunId::new("run").unwrap(),
            TurnId::new("turn").unwrap(),
            CallId::new("call").unwrap(),
            port.describe().id().clone(),
            NormalizedArgs::new(r#"{"text":"hello ; $(test)"}"#).unwrap(),
        );
        let context = ToolContext::new(
            1024,
            std::time::Duration::from_secs(1),
            false,
            ApprovedScope::new("tool:plugin_fixture_echo").unwrap(),
        )
        .unwrap();
        let outcome = port.execute(&call, &context);
        assert_eq!(outcome.status(), ExecutionStatus::Succeeded);
        assert!(outcome.content().contains("hello ; $(test)"));
        enabled.store(false, Ordering::Release);
        let outcome = port.execute(&call, &context);
        assert_eq!(outcome.status(), ExecutionStatus::Denied);
        assert_eq!(outcome.effect(), EffectState::NotStarted);
    }
}
