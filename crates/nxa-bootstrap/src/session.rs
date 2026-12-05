//! Per-session provider and built-in tool assembly shared by transport frontends.
//!
//! The functions here take already-validated user configuration plus
//! host-owned parameters. They never lock global state, print, register
//! transport-specific plugins, or read the process environment for
//! credentials; the credential lookup is supplied by the caller.

use std::path::{Path, PathBuf};

use nxa_config::{
    ConfigError, CredentialRef, ModelEntry, ProviderProfile, ProviderSettings, ToolsSettings,
    UserConfig,
};
use nxa_core::{
    ContextManagementSettings, Limits, ProviderCapabilities, ProviderPort, ReasoningEffort,
    ToolRegistration,
};
use nxa_openai::OpenAiProvider;
use nxa_runtime::Policy;

/// Tool wiring for demo sessions. Fakes are the default: nothing touches
/// the real filesystem. `RealFiles` executes jailed `host_read`, `host_list`,
/// `host_search`, `host_write`, `host_patch`, and sandboxed `host_exec` tools (strict mutations and exec require approval); the root is
/// validated up front and per session. On Windows, `RealFiles` only
/// registers project-local `host_read` and `host_list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolsMode {
    /// Scripted doubles only; the default.
    Fakes,
    /// Real jailed reads and approval-gated writes rooted here.
    RealFiles {
        /// Canonical jail root.
        root: std::path::PathBuf,
    },
    /// Development file/exec tools with session-scoped external grants.
    Development { root: std::path::PathBuf },
    /// Explicitly selected container tools bound to this workspace and the
    /// operator-supplied immutable images. Available only with the `container`
    /// feature; this mode remains distinct from local `Development` tools.
    #[cfg(feature = "container")]
    Container {
        root: std::path::PathBuf,
        gateway_image: String,
        workload_image: String,
    },
}

/// Coarse failure class a transport maps to its own status or exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionBuildErrorKind {
    /// The request or configuration names an invalid selection.
    InvalidRequest,
    /// The request conflicts with current state.
    Conflict,
    /// A required external dependency is not ready.
    Unavailable,
    /// The selected provider credential cannot be resolved.
    CredentialUnavailable,
    /// The selected adapter does not satisfy the runtime requirements.
    UnsupportedCapability,
    /// Host assembly failed.
    Internal,
}

/// Typed session-assembly failure carrying a static diagnostic and an
/// optional non-secret detail for the caller to report.
#[derive(Debug)]
pub struct SessionBuildError {
    kind: SessionBuildErrorKind,
    message: &'static str,
    detail: Option<String>,
}

impl SessionBuildError {
    fn new(kind: SessionBuildErrorKind, message: &'static str) -> Self {
        Self {
            kind,
            message,
            detail: None,
        }
    }

    #[cfg(all(unix, feature = "container"))]
    fn with_detail(mut self, detail: String) -> Self {
        self.detail = Some(detail);
        self
    }

    /// Returns the failure class.
    #[must_use]
    pub fn kind(&self) -> SessionBuildErrorKind {
        self.kind
    }

    /// Returns the static diagnostic.
    #[must_use]
    pub fn message(&self) -> &'static str {
        self.message
    }

    /// Returns the host-side detail when one exists. It never contains
    /// credentials or provider output.
    #[must_use]
    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }
}

fn invalid(message: &'static str) -> SessionBuildError {
    SessionBuildError::new(SessionBuildErrorKind::InvalidRequest, message)
}

#[allow(dead_code)] // Used by the native Windows and unavailable-platform branches.
fn conflict(message: &'static str) -> SessionBuildError {
    SessionBuildError::new(SessionBuildErrorKind::Conflict, message)
}

#[allow(dead_code)] // Used by the container branch when that feature is enabled.
fn unavailable(message: &'static str) -> SessionBuildError {
    SessionBuildError::new(SessionBuildErrorKind::Unavailable, message)
}

fn credential_unavailable(message: &'static str) -> SessionBuildError {
    SessionBuildError::new(SessionBuildErrorKind::CredentialUnavailable, message)
}

fn internal(message: &'static str) -> SessionBuildError {
    SessionBuildError::new(SessionBuildErrorKind::Internal, message)
}

/// Host-owned inputs for [`session_tools`]. The transport supplies its own
/// mutation table, Windows command backend, and desktop-launcher selection.
pub struct SessionToolsRequest<'a> {
    pub mode: &'a ToolsMode,
    pub project_root: Option<&'a Path>,
    pub settings: &'a ToolsSettings,
    #[cfg(unix)]
    pub mutation_ownership: Option<&'a nxa_tools::MutationOwnership>,
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    pub windows_beta: Option<&'a std::sync::Arc<nxa_tools::windows_exec::WindowsBetaExec>>,
    pub desktop_launcher: bool,
}

/// Builds the policy and built-in tool registrations for one session root.
/// A project override is accepted only for the local real-tool modes.
pub fn session_tools(
    request: SessionToolsRequest<'_>,
) -> Result<(Policy, Vec<ToolRegistration>), SessionBuildError> {
    match request.mode {
        ToolsMode::Fakes => {
            if request.project_root.is_some() {
                return Err(invalid("projects are not enabled"));
            }
            Ok((
                Policy::m0_test(),
                vec![
                    ToolRegistration::read(std::sync::Arc::new(nxa_fakes::FakeTool::read_only())),
                    ToolRegistration::mutation(
                        std::sync::Arc::new(nxa_fakes::FakeTool::mutation()),
                    ),
                ],
            ))
        }
        #[cfg(unix)]
        ToolsMode::Development { root } => {
            let root = request.project_root.unwrap_or(root);
            let policy =
                Policy::development(root).map_err(|_| internal("tool permissions are invalid"))?;
            let tools = nxa_tools::development_tools_with_ownership(
                root,
                request.settings,
                request.mutation_ownership.cloned(),
            )
            .map_err(|_| internal("tool wiring is invalid"))?;
            Ok((policy, tools))
        }
        #[cfg(unix)]
        ToolsMode::RealFiles { root } => {
            let root = request.project_root.unwrap_or(root);
            let tools = nxa_tools::strict_tools_with_settings(root, request.settings)
                .map_err(|_| internal("tool wiring is invalid"))?;
            Ok((Policy::m0_test(), tools))
        }
        #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
        ToolsMode::RealFiles { root } => {
            #[cfg(feature = "windows-beta")]
            if request.windows_beta.is_some() && request.project_root.is_some() {
                return Err(conflict("Windows Beta uses only the startup project"));
            }
            let tools = nxa_tools::windows_workspace_read_tools(
                request.project_root.unwrap_or(root),
                request.settings,
            )
            .map_err(|_| internal("Windows project read tools are unavailable"))?;
            #[cfg(feature = "windows-beta")]
            let (policy, tools) =
                {
                    let mut tools = tools;
                    let mut policy = Policy::m0_test();
                    if let Some(command) = request.windows_beta {
                        tools.push(
                            nxa_tools::windows_workspace_search_tool(root, request.settings)
                                .map_err(|_| internal("Windows project search is unavailable"))?,
                        );
                        tools.push(nxa_tools::windows_workspace_create_tool(root).map_err(
                            |_| internal("Windows project file creation is unavailable"),
                        )?);
                        tools.push(command.registration());
                        if request.desktop_launcher {
                            policy = Policy::windows_beta();
                        }
                    }
                    (policy, tools)
                };
            #[cfg(not(feature = "windows-beta"))]
            let policy = Policy::m0_test();
            Ok((policy, tools))
        }
        #[cfg(not(any(
            unix,
            all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")
        )))]
        ToolsMode::RealFiles { root: _ } => Err(conflict("tool mode is unavailable on Windows")),
        #[cfg(not(unix))]
        _ => Err(conflict("tool mode is unavailable on Windows")),
        #[cfg(all(unix, feature = "container"))]
        ToolsMode::Container {
            root,
            gateway_image,
            workload_image,
        } => {
            if request.project_root.is_some() {
                return Err(invalid("projects are not enabled"));
            }
            let tools = nxa_container::tool_registrations_with_settings(
                root,
                gateway_image,
                workload_image,
                request.settings,
            )
            .map_err(|error| {
                // ContainerError contains fixed host-side diagnostics only,
                // never Docker output, environment values, or credentials.
                unavailable("container environment is unavailable").with_detail(error.to_string())
            })?;
            Ok((Policy::container(), tools))
        }
    }
}

/// Returns the stored-credential file beside the configuration file, or the
/// platform default when no configuration path is configured.
#[must_use]
pub fn credentials_path(config_path: Option<&Path>) -> Option<PathBuf> {
    config_path
        .map(|path| path.with_file_name("credentials.json"))
        .or_else(nxa_config::credentials_path)
}

/// Resolves a provider credential from the Windows managed store when one is
/// bound, otherwise from the sidecar file beside the configuration (or the
/// platform default) and finally the environment reference.
#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub fn resolve_provider_credential(
    config: &UserConfig,
    config_path: Option<&Path>,
    windows_config: Option<&nxa_config::WindowsConfigStore>,
    credential: &CredentialRef,
) -> Result<String, ConfigError> {
    if let (Some(store), CredentialRef::Stored { provider }) = (windows_config, credential) {
        return store.resolve_stored(config, provider);
    }
    nxa_config::resolve_credential_at(credential, credentials_path(config_path).as_deref())
}

/// Resolves a provider credential from the sidecar file beside the
/// configuration (or the platform default) and finally the environment
/// reference.
#[cfg(not(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")))]
pub fn resolve_provider_credential(
    config: &UserConfig,
    config_path: Option<&Path>,
    credential: &CredentialRef,
) -> Result<String, ConfigError> {
    let _ = config;
    nxa_config::resolve_credential_at(credential, credentials_path(config_path).as_deref())
}

/// Whether an adapter's declared capabilities satisfy the runtime budgets.
/// Unknown adapter limits are accepted; known limits must cover the effective
/// runtime bound after applying the conversation and tool-output ceilings.
#[must_use]
pub fn adapter_satisfies_requirements(
    capabilities: &ProviderCapabilities,
    limits: &Limits,
) -> bool {
    capabilities.text
        && capabilities.streaming
        && capabilities.tool_calls
        && capabilities.max_context_items.is_none_or(|maximum| {
            maximum as usize
                >= limits
                    .retained_context_items
                    .min(nxa_core::provider::MAX_CONVERSATION_ITEMS)
        })
        && capabilities.max_output_bytes.is_none_or(|maximum| {
            maximum as usize
                >= limits
                    .max_tool_output_bytes
                    .min(Limits::M0_TEST_TOOL_OUTPUT_BYTES)
        })
}

fn admit_capabilities(
    capabilities: &ProviderCapabilities,
    limits: &Limits,
) -> Result<(), SessionBuildError> {
    if adapter_satisfies_requirements(capabilities, limits) {
        Ok(())
    } else {
        Err(SessionBuildError::new(
            SessionBuildErrorKind::UnsupportedCapability,
            "provider capabilities do not satisfy runtime requirements",
        ))
    }
}

/// A fully admitted provider selection whose context discovery has not run
/// yet, so the caller can release its configuration lock first.
pub struct SelectedProvider {
    profile: ProviderProfile,
    entry: Option<ModelEntry>,
    context_management: ContextManagementSettings,
    adapter: OpenAiProvider,
}

impl SelectedProvider {
    /// Applies context management and best-effort discovery, returning the
    /// live adapter plus the optional bound profile/model pair.
    #[must_use]
    pub fn finish(self) -> (OpenAiProvider, Option<(ProviderProfile, ModelEntry)>) {
        let (adapter, binding) = self.into_parts();
        let adapter = if adapter.supports_context_discovery() {
            adapter.discover_context_management()
        } else {
            adapter
        };
        (adapter, binding)
    }

    /// Applies context management without context discovery, returning the
    /// adapter plus the optional bound profile/model pair. Callers that defer
    /// discovery to the start of a run use this instead of [`Self::finish`].
    #[must_use]
    pub fn into_parts(self) -> (OpenAiProvider, Option<(ProviderProfile, ModelEntry)>) {
        let adapter = self
            .adapter
            .with_context_management(self.context_management);
        (adapter, self.entry.map(|entry| (self.profile, entry)))
    }
}

/// Resolves a configured provider plus an optional model override to an
/// admitted adapter without opening a socket. The supplied closure resolves
/// the credential reference before any connection is attempted.
pub fn select_provider<F>(
    config: &UserConfig,
    id: &str,
    model: Option<&str>,
    provider_settings: &ProviderSettings,
    limits: &Limits,
    resolve_credential: F,
) -> Result<SelectedProvider, SessionBuildError>
where
    F: FnOnce(&UserConfig, &CredentialRef) -> Result<String, ConfigError>,
{
    let profile = config
        .provider(id)
        .ok_or_else(|| invalid("selected provider is unknown"))?
        .clone();
    let entry = match model {
        None => None,
        Some(name) => {
            let entry = config
                .model(name)
                .ok_or_else(|| invalid("selected model is unknown"))?;
            if entry.provider != id {
                return Err(invalid("selected model belongs to another provider"));
            }
            Some(entry.clone())
        }
    };
    let context_management = resolve_context_management(config, id, model)?;
    let mut profile = profile;
    profile.task_reasoning_effort = resolve_task_reasoning_effort(config, id, model)?;
    if !profile.enabled {
        return Err(invalid("selected provider is disabled"));
    }
    let vendor = entry
        .as_ref()
        .map_or(profile.default_model.as_str(), |entry| &entry.name);
    let credential_value = resolve_credential(config, &profile.credential)
        .map_err(|_| credential_unavailable("provider credential is unavailable"))?;
    let adapter = OpenAiProvider::from_profile(&profile, vendor)
        .and_then(|adapter| adapter.with_operational_settings(provider_settings))
        .map_err(|_| invalid("selected provider is invalid"))?;
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    if matches!(&profile.credential, CredentialRef::Stored { .. }) && !adapter.allows_saved_key() {
        return Err(invalid(
            "saved API keys require HTTPS or a literal loopback address",
        ));
    }
    admit_capabilities(&adapter.capabilities(), limits)?;
    Ok(SelectedProvider {
        profile,
        entry,
        context_management,
        adapter: adapter.with_resolved_credential(credential_value),
    })
}

fn resolve_context_management(
    config: &UserConfig,
    id: &str,
    model: Option<&str>,
) -> Result<ContextManagementSettings, SessionBuildError> {
    config
        .context_management_for(id, model)
        .map_err(|_| invalid("selected model context configuration is invalid"))
}

fn resolve_task_reasoning_effort(
    config: &UserConfig,
    id: &str,
    model: Option<&str>,
) -> Result<Option<ReasoningEffort>, SessionBuildError> {
    config
        .task_reasoning_effort_for(id, model)
        .map_err(|_| invalid("selected model thinking configuration is invalid"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nxa_config::AdapterKind;
    use nxa_core::ContextManagementPolicy;

    fn config() -> UserConfig {
        let mut config = UserConfig::default_config();
        config
            .add_provider(
                ProviderProfile::new(
                    "gated",
                    "Gated",
                    AdapterKind::Direct,
                    Some("http://127.0.0.1:1/v1".to_owned()),
                    CredentialRef::env_var("NXA_BOOTSTRAP_UNIT_ABSENT_9F2C").expect("valid"),
                    "m",
                )
                .expect("valid provider builds"),
            )
            .expect("provider admits");
        config
            .add_model(ModelEntry::new("gated-fast", "gated", "f").expect("valid"))
            .expect("model admits");
        config
    }

    fn failure<T>(result: Result<T, SessionBuildError>) -> SessionBuildError {
        match result {
            Ok(_) => panic!("expected a session build failure"),
            Err(error) => error,
        }
    }

    fn ok_credential(_: &UserConfig, _: &CredentialRef) -> Result<String, ConfigError> {
        Ok("test-value".to_owned())
    }

    fn server_limits() -> Limits {
        nxa_config::SettingsProfile::Server.default_limits()
    }

    #[cfg(not(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")))]
    fn resolve_credential(
        config: &UserConfig,
        path: Option<&Path>,
        credential: &CredentialRef,
    ) -> Result<String, ConfigError> {
        resolve_provider_credential(config, path, credential)
    }

    #[test]
    fn unknown_provider_is_invalid_request() {
        let error = failure(select_provider(
            &config(),
            "absent",
            None,
            &ProviderSettings::default(),
            &server_limits(),
            ok_credential,
        ));
        assert_eq!(error.kind(), SessionBuildErrorKind::InvalidRequest);
        assert_eq!(error.message(), "selected provider is unknown");
    }

    #[test]
    fn disabled_provider_is_invalid_request() {
        let mut config = config();
        let mut disabled = ProviderProfile::new(
            "disabled",
            "Disabled",
            AdapterKind::Direct,
            None,
            CredentialRef::env_var("NXA_BOOTSTRAP_UNIT_ABSENT_9F2C").expect("valid"),
            "m",
        )
        .expect("valid provider builds");
        disabled.enabled = false;
        config.add_provider(disabled).expect("provider admits");
        let error = failure(select_provider(
            &config,
            "disabled",
            None,
            &ProviderSettings::default(),
            &server_limits(),
            ok_credential,
        ));
        assert_eq!(error.kind(), SessionBuildErrorKind::InvalidRequest);
        assert_eq!(error.message(), "selected provider is disabled");
    }

    #[test]
    fn model_from_another_provider_is_invalid_request() {
        let mut config = config();
        config
            .add_provider(
                ProviderProfile::new(
                    "second",
                    "Second",
                    AdapterKind::Direct,
                    None,
                    CredentialRef::env_var("NXA_BOOTSTRAP_UNIT_ABSENT_9F2C").expect("valid"),
                    "m",
                )
                .expect("valid provider builds"),
            )
            .expect("provider admits");
        config
            .add_model(ModelEntry::new("second-fast", "second", "f").expect("valid"))
            .expect("model admits");
        let error = failure(select_provider(
            &config,
            "gated",
            Some("second-fast"),
            &ProviderSettings::default(),
            &server_limits(),
            ok_credential,
        ));
        assert_eq!(error.kind(), SessionBuildErrorKind::InvalidRequest);
        assert_eq!(
            error.message(),
            "selected model belongs to another provider"
        );
    }

    #[test]
    fn model_without_a_matching_entry_is_invalid_request() {
        let error = failure(select_provider(
            &config(),
            "gated",
            Some("absent"),
            &ProviderSettings::default(),
            &server_limits(),
            ok_credential,
        ));
        assert_eq!(error.kind(), SessionBuildErrorKind::InvalidRequest);
        assert_eq!(error.message(), "selected model is unknown");
    }

    #[test]
    fn unavailable_credential_is_credential_unavailable() {
        let error = failure(select_provider(
            &config(),
            "gated",
            None,
            &ProviderSettings::default(),
            &server_limits(),
            |_, credential| nxa_config::resolve_credential_at(credential, None),
        ));
        assert_eq!(error.kind(), SessionBuildErrorKind::CredentialUnavailable);
        assert_eq!(error.message(), "provider credential is unavailable");
    }

    #[test]
    fn server_default_limits_admit_the_current_openai_adapter() {
        let limits = server_limits();
        let selection = select_provider(
            &config(),
            "gated",
            Some("gated-fast"),
            &ProviderSettings::default(),
            &limits,
            ok_credential,
        )
        .expect("the current adapter satisfies the server limits");
        let (adapter, binding) = selection.into_parts();
        assert!(adapter_satisfies_requirements(
            &adapter.capabilities(),
            &limits
        ));
        let binding = binding.expect("the selected model is returned as a binding");
        assert_eq!(binding.0.id, "gated");
        assert_eq!(binding.1.id, "gated-fast");

        let mut capabilities = adapter.capabilities();
        capabilities.tool_calls = false;
        assert!(!adapter_satisfies_requirements(&capabilities, &limits));
    }

    #[test]
    fn unsatisfied_capabilities_are_unsupported_capability() {
        let mut capabilities = nxa_openai::OpenAiProvider::new(
            "https://example.invalid",
            CredentialRef::env_var("NXA_BOOTSTRAP_UNIT_ABSENT_9F2C").expect("valid"),
            "m",
        )
        .expect("adapter builds")
        .capabilities();
        capabilities.tool_calls = false;
        assert!(!adapter_satisfies_requirements(
            &capabilities,
            &server_limits()
        ));
        let error = failure(admit_capabilities(&capabilities, &server_limits()));
        assert_eq!(error.kind(), SessionBuildErrorKind::UnsupportedCapability);
        assert_eq!(
            error.message(),
            "provider capabilities do not satisfy runtime requirements"
        );
    }

    #[test]
    fn credentials_path_is_beside_the_configuration_file() {
        let config_path = Path::new("settings/provider.json");
        assert_eq!(
            credentials_path(Some(config_path)),
            Some(config_path.with_file_name("credentials.json"))
        );
    }

    #[cfg(not(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")))]
    #[test]
    fn stored_credentials_resolve_beside_the_configuration_file() {
        let fixture = fixture_root("credentials");
        let config_path = fixture.join("provider.json");
        std::fs::write(
            fixture.join("credentials.json"),
            r#"{"gated":"stored-value"}"#,
        )
        .unwrap();
        let credential = CredentialRef::stored("gated").expect("valid reference");
        assert_eq!(
            resolve_credential(&config(), Some(&config_path), &credential).unwrap(),
            "stored-value"
        );
        std::fs::remove_dir_all(fixture).unwrap();
    }

    #[cfg(not(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")))]
    #[test]
    fn missing_stored_credentials_keep_the_underlying_failure() {
        let fixture = fixture_root("credentials-missing");
        let config_path = fixture.join("provider.json");
        let credential = CredentialRef::stored("gated").expect("valid reference");
        assert!(resolve_credential(&config(), Some(&config_path), &credential).is_err());
        std::fs::remove_dir_all(fixture).unwrap();
    }

    #[test]
    fn invalid_context_and_thinking_configuration_map_to_invalid_request() {
        let mut config = config();
        config
            .add_provider(
                ProviderProfile::new(
                    "second",
                    "Second",
                    AdapterKind::Direct,
                    None,
                    CredentialRef::env_var("NXA_BOOTSTRAP_UNIT_ABSENT_9F2C").expect("valid"),
                    "m",
                )
                .expect("valid provider builds"),
            )
            .expect("provider admits");
        config
            .add_model(ModelEntry::new("second-fast", "second", "f").expect("valid"))
            .expect("model admits");
        set_valid_global_context(&mut config);

        let context = failure(resolve_context_management(
            &config,
            "gated",
            Some("second-fast"),
        ));
        assert_eq!(context.kind(), SessionBuildErrorKind::InvalidRequest);
        assert_eq!(
            context.message(),
            "selected model context configuration is invalid"
        );

        let thinking = failure(resolve_task_reasoning_effort(
            &config,
            "gated",
            Some("second-fast"),
        ));
        assert_eq!(thinking.kind(), SessionBuildErrorKind::InvalidRequest);
        assert_eq!(
            thinking.message(),
            "selected model thinking configuration is invalid"
        );
    }

    fn set_valid_global_context(config: &mut UserConfig) {
        config.set_context_management(
            ContextManagementPolicy::new(65, 10, nxa_core::ContextCompactionStrategy::Summarize)
                .expect("valid context policy"),
        );
    }

    fn fixture_root(label: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "nxa-bootstrap-session-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[cfg(unix)]
    fn requests<'a>(mode: &'a ToolsMode, settings: &'a ToolsSettings) -> SessionToolsRequest<'a> {
        SessionToolsRequest {
            mode,
            project_root: None,
            settings,
            #[cfg(unix)]
            mutation_ownership: None,
            #[cfg(all(
                target_os = "windows",
                target_arch = "x86_64",
                target_env = "msvc",
                feature = "windows-beta"
            ))]
            windows_beta: None,
            desktop_launcher: false,
        }
    }

    #[test]
    fn fakes_mode_rejects_a_project_root() {
        let root = fixture_root("fakes");
        let error = failure(session_tools(SessionToolsRequest {
            mode: &ToolsMode::Fakes,
            project_root: Some(&root),
            settings: &ToolsSettings::default(),
            #[cfg(unix)]
            mutation_ownership: None,
            #[cfg(all(
                target_os = "windows",
                target_arch = "x86_64",
                target_env = "msvc",
                feature = "windows-beta"
            ))]
            windows_beta: None,
            desktop_launcher: false,
        }));
        assert_eq!(error.kind(), SessionBuildErrorKind::InvalidRequest);
        assert_eq!(error.message(), "projects are not enabled");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn development_mode_selects_the_development_policy() {
        let root = fixture_root("development");
        let mode = ToolsMode::Development { root: root.clone() };
        let settings = ToolsSettings::default();
        let (policy, tools) = session_tools(requests(&mode, &settings)).ok().unwrap();
        assert!(policy.is_development());
        assert!(!tools.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn strict_real_files_selects_the_m0_policy() {
        let root = fixture_root("strict");
        let mode = ToolsMode::RealFiles { root: root.clone() };
        let settings = ToolsSettings::default();
        let (policy, _) = session_tools(requests(&mode, &settings)).ok().unwrap();
        assert!(!policy.is_development());
        assert!(!policy.is_container());
        assert_eq!(policy.revision(), Policy::m0_test().revision());
        std::fs::remove_dir_all(root).unwrap();
    }
}
