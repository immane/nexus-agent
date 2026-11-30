//! Declarative command tools; manifests never execute during registration.

use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use nexus_core::{
    AgentError, EffectState, ErrorCategory, Evidence, ExecutionStatus, RetryGuidance, ToolCall,
    ToolContext, ToolId, ToolOutcome, ToolPort, ToolRegistration, ToolSpec, ids::M0_REVISION,
    tool::ToolAvailability,
};
use serde_json::{Value, json};

use crate::SandboxedExecutor;

/// Maximum compact JSON bytes per command-plugin manifest.
pub const MAX_MANIFEST_BYTES: usize = 16 * 1024;
/// Upper bound on canonical JSON delivered to a command's stdin.
const MAX_STDIN_BYTES: usize = 16 * 1024;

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
    json_stdin: bool,
}

pub struct Manifest {
    pub id: String,
    tools: Vec<CommandTool>,
}

/// One enablement generation, shared by every registration made under it.
/// Revoking a grant is permanent; enabling again creates a new grant.
pub struct PluginGrant {
    enabled: AtomicBool,
    launch: Mutex<()>,
}

impl PluginGrant {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled: AtomicBool::new(enabled),
            launch: Mutex::new(()),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    pub fn revoke(&self) {
        let _launch = self.launch.lock().expect("plugin launch lockable");
        self.enabled.store(false, Ordering::Release);
    }

    // Keep the guard through OS process creation, never through execution or I/O.
    pub(crate) fn while_enabled<T>(&self, launch: impl FnOnce() -> T) -> Option<T> {
        let _launch = self.launch.lock().expect("plugin launch lockable");
        self.is_enabled().then(launch)
    }
}

impl Manifest {
    pub fn parse(value: &Value) -> Result<Self, AgentError> {
        if value.to_string().len() > MAX_MANIFEST_BYTES {
            return Err(invalid());
        }
        let parse = || {
            let version = value["version"].as_u64()?;
            if value.as_object()?.len() != 3 || !matches!(version, 1 | 2) {
                return None;
            }
            let id = name(&value["id"])?;
            let entries = value["tools"].as_array()?;
            if !(1..=8).contains(&entries.len()) {
                return None;
            }
            let mut tools: Vec<CommandTool> = Vec::with_capacity(entries.len());
            for entry in entries {
                let json_stdin = version == 2;
                if entry.as_object()?.len() != if json_stdin { 4 } else { 3 } {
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
                let parts = if json_stdin {
                    let exec = &entry["exec"];
                    if exec.as_object()?.len() != 2 || exec["input"] != "json-stdin" {
                        return None;
                    }
                    exec["argv"].as_array()?
                } else {
                    entry["argv"].as_array()?
                };
                if !(1..=16).contains(&parts.len()) || !Path::new(parts[0].as_str()?).is_absolute()
                {
                    return None;
                }
                let mut argv = Vec::with_capacity(parts.len());
                let mut fields = serde_json::Map::new();
                for part in parts {
                    if let Some(text) = part.as_str() {
                        if text.is_empty()
                            || text.len() > 256
                            || text.chars().any(escape_preview_char)
                        {
                            return None;
                        }
                        argv.push(Arg::Literal(text.to_owned()));
                    } else {
                        if json_stdin || part.as_object()?.len() != 1 {
                            return None;
                        }
                        let key = name(&part["arg"])?;
                        fields.insert(key.to_owned(), json!({"type":"string"}));
                        argv.push(Arg::Input(key.to_owned()));
                    }
                }
                let schema = if json_stdin {
                    let schema = entry["input_schema"].to_string();
                    nexus_validation::CompiledSchema::compile(&schema).ok()?;
                    schema
                } else {
                    let required: Vec<_> = fields.keys().collect();
                    json!({"type":"object","properties":fields,"required":required,"additionalProperties":false}).to_string()
                };
                tools.push(CommandTool {
                    spec: ToolSpec::new(id, description, schema).ok()?,
                    argv,
                    json_stdin,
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
        grant: Arc<PluginGrant>,
    ) -> impl Iterator<Item = ToolRegistration> {
        self.tools.into_iter().map(move |tool| {
            ToolRegistration::process(Arc::new(PluginTool {
                tool,
                executor: executor.clone(),
                grant: grant.clone(),
            }))
        })
    }

    pub fn tool_count(&self) -> usize {
        self.tools.len()
    }
}

struct PluginTool {
    tool: CommandTool,
    executor: Arc<SandboxedExecutor>,
    grant: Arc<PluginGrant>,
}

impl CommandTool {
    fn with_argv<R>(
        &self,
        call: &ToolCall,
        f: impl FnOnce(&[&str], Option<&[u8]>, String) -> R,
    ) -> Result<R, AgentError> {
        let input = call.args().as_str();
        let args = if self.json_stdin {
            if input.len() > MAX_STDIN_BYTES {
                return Err(invalid());
            }
            Value::Null
        } else {
            serde_json::from_str(input).map_err(|_| invalid())?
        };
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
        let command = serde_json::to_string(&argv).map_err(|_| invalid())?;
        if self.json_stdin {
            // Canonical arguments were validated by the runtime. Escape invisible
            // characters in the view without changing the bytes sent to the tool.
            use std::fmt::Write as _;
            let mut preview = format!("{{\"argv\":{command},\"stdin\":");
            for c in input.chars() {
                if escape_preview_char(c) {
                    write!(preview, "\\u{:04x}", u32::from(c)).expect("writing to string");
                } else {
                    preview.push(c);
                }
            }
            preview.push('}');
            if preview.len() > nexus_core::commands::MAX_FULL_APPROVAL_PREVIEW_BYTES {
                return Err(invalid());
            }
            return Ok(f(&argv, Some(input.as_bytes()), preview));
        }
        let preview = command;
        // Refuse commands that cannot be shown in full for exact-call approval.
        if preview.len() > nexus_core::commands::MAX_SUMMARY_BYTES
            || preview
                .chars()
                .any(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        {
            return Err(invalid());
        }
        Ok(f(&argv, None, preview))
    }
}

fn escape_preview_char(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

impl ToolPort for PluginTool {
    fn describe(&self) -> ToolSpec {
        self.tool.spec.clone()
    }

    fn approval_preview(&self, call: &ToolCall) -> Result<Option<String>, AgentError> {
        self.tool.with_argv(call, |_, _, preview| Some(preview))
    }

    fn availability(&self) -> ToolAvailability {
        if self.grant.is_enabled() {
            ToolAvailability::Revocable
        } else {
            ToolAvailability::Revoked
        }
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        self.tool
            .with_argv(call, |argv, input, _| {
                self.executor
                    .execute_argv(argv, input, context, &self.grant)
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

    fn structured_manifest(argv: &[&str]) -> Value {
        json!({"version":2,"id":"fixture","tools":[
            {"name":"json","description":"Process input","input_schema":{
                "type":"object","properties":{
                    "query":{"type":"string"},
                    "limits":{"type":"array","items":{"type":"integer"}}
                },"required":["query","limits"],"additionalProperties":false
            },"exec":{"argv":argv,"input":"json-stdin"}}
        ]})
    }

    fn structured_call(tool: &ToolSpec, input: &str) -> Result<ToolCall, AgentError> {
        let args = nexus_validation::CompiledSchema::compile(tool.input_schema_json())?
            .validate(input, nexus_core::Limits::M0_TEST_ARG_ASSEMBLY_BYTES)?;
        Ok(ToolCall::new(
            RunId::new("run").unwrap(),
            TurnId::new("turn").unwrap(),
            CallId::new("call").unwrap(),
            tool.id().clone(),
            args,
        ))
    }

    #[test]
    fn structured_input_is_validated_and_preserved_in_the_approval() {
        let mut value = structured_manifest(&["/bin/cat"]);
        let manifest = Manifest::parse(&value).unwrap();
        let tool = &manifest.tools[0];
        let input = json!({"query":format!("{}\u{202e}\nnext", "x".repeat(2048)), "limits":[4, 6]});
        let call = structured_call(&tool.spec, &input.to_string()).unwrap();
        tool.with_argv(&call, |argv, bytes, preview| {
            assert_eq!(argv, ["/bin/cat"]);
            assert_eq!(bytes.unwrap(), call.args().as_str().as_bytes());
            assert!(preview.len() > 1024 && preview.contains("\\u202e"));
            assert_eq!(
                serde_json::from_str::<Value>(&preview).unwrap()["stdin"],
                input
            );
        })
        .unwrap();
        assert!(structured_call(&tool.spec, r#"{"query":"x","limits":[1.5]}"#).is_err());
        let large = json!({"query":"x".repeat(MAX_STDIN_BYTES),"limits":[]});
        let call = structured_call(&tool.spec, &large.to_string()).unwrap();
        assert!(tool.with_argv(&call, |_, _, _| ()).is_err());
        value["tools"][0]["input_schema"]["$ref"] = json!("unsupported");
        assert!(Manifest::parse(&value).is_err());
        value = structured_manifest(&["/bin/cat"]);
        value["tools"][0]["exec"]["argv"] = json!(["/bin/cat", {"arg":"query"}]);
        assert!(Manifest::parse(&value).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn stdin_shares_the_sandbox_io_loop_and_deadline() {
        use nexus_core::{ApprovedScope, CancellationToken};
        use std::time::{Duration, Instant};
        let executor = Arc::new(
            SandboxedExecutor::with_root(Path::new(env!("CARGO_MANIFEST_DIR")))
                .unwrap()
                .with_network_access(false),
        );
        assert!(executor.sandbox_available());
        let grant = Arc::new(PluginGrant::new(true));
        let invoke = |argv: &[&str], input: Value, duration: Duration| {
            let tool = Manifest::parse(&structured_manifest(argv))
                .unwrap()
                .register(executor.clone(), grant.clone())
                .next()
                .unwrap();
            let port = tool.port();
            let call = structured_call(&port.describe(), &input.to_string()).unwrap();
            let context = ToolContext::new(
                4096,
                duration,
                false,
                ApprovedScope::new("tool:plugin_fixture_json").unwrap(),
            )
            .unwrap()
            .with_control(CancellationToken::new(), Instant::now() + duration);
            port.execute(&call, &context)
        };
        let small = json!({"query":"literal ; $(test)","limits":[3.0, -4.0]});
        let result = invoke(&["/bin/cat"], small.clone(), Duration::from_secs(3));
        assert_eq!(result.status(), ExecutionStatus::Succeeded);
        let wire: Value = serde_json::from_str(result.content()).unwrap();
        assert_eq!(wire["query"], small["query"]);
        assert_eq!(
            serde_json::from_value::<Vec<i64>>(wire["limits"].clone()).unwrap(),
            [3, -4]
        );
        let large = json!({"query":"x".repeat(15_000),"limits":[3]});
        let result = invoke(
            &[
                "/bin/sh",
                "-c",
                "/usr/bin/head -c 131072 /dev/zero && /bin/cat",
            ],
            large.clone(),
            Duration::from_secs(3),
        );
        assert_eq!(result.status(), ExecutionStatus::Succeeded);
        let result = invoke(&["/bin/sleep", "10"], large, Duration::from_millis(120));
        assert_eq!(result.status(), ExecutionStatus::TimedOut);
        assert_eq!(result.effect(), EffectState::Unknown);
    }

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
        echo.with_argv(&call(literal), |argv, input, preview| {
            assert_eq!(argv, ["/bin/echo", literal]);
            assert!(input.is_none());
            assert_eq!(serde_json::from_str::<Vec<String>>(&preview).unwrap(), argv);
        })
        .unwrap();
        assert!(echo.with_argv(&call("--option"), |_, _, _| ()).is_err());
        assert!(
            echo.with_argv(&call(&"x".repeat(1024)), |_, _, _| ())
                .is_err()
        );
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
        let grant = Arc::new(PluginGrant::new(true));
        let registration = manifest.register(executor, grant.clone()).next().unwrap();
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
        grant.revoke();
        let outcome = port.execute(&call, &context);
        assert_eq!(outcome.status(), ExecutionStatus::Denied);
        assert_eq!(outcome.effect(), EffectState::NotStarted);
    }
}
