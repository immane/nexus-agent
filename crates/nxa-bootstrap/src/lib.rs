//! Production process initialization shared by transport frontends.
//!
//! This crate resolves user configuration and operational settings, applies
//! launch constraints, opens the explicitly selected session store, and
//! returns typed failures. It never prints, reads stdin, binds sockets,
//! terminates the process, or constructs a transport.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-beta"
))]
use nxa_config::WindowsConfigStore;
#[cfg(unix)]
use nxa_config::projects::path_near_config;
use nxa_config::projects::{ProjectCatalog, ProjectError};
use nxa_config::{
    ConfigError, EffectiveSettings, SettingsProfile, UserConfig, load, load_settings, resolve_path,
};
use nxa_runtime::SessionStoreHandle;
use nxa_session::FileSessionStore;

pub mod session;

pub use nxa_config::{ExecutionMode, ServerToolsMode};

/// Default loopback port.
pub const DEFAULT_PORT: u16 = 8471;

/// Parsed command-line overrides that select production initialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchRequest {
    pub config: Option<String>,
    pub base_config: Option<PathBuf>,
    pub config_overlays: Vec<PathBuf>,
    pub network_access: Option<bool>,
    pub windows_beta: bool,
    pub port: Option<u16>,
    pub tools: Option<ServerToolsMode>,
    pub strict_tools: bool,
    pub tools_root: Option<String>,
    pub execution: Option<ExecutionMode>,
    pub gateway_image: Option<String>,
    pub workload_image: Option<String>,
    pub auth_token_env: Option<String>,
    pub benchmark_pilot: bool,
    pub session_store: Option<String>,
    /// Overrides the profile selected from `benchmark_pilot` (Server) when set.
    pub settings_profile: Option<SettingsProfile>,
}

/// A non-fatal startup notice that the caller reports on stderr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootstrapNotice {
    /// No explicit, environment, or platform configuration path exists.
    NoConfigurationPath,
    /// The resolved path does not contain a configuration file.
    MissingConfigurationFile(PathBuf),
}

impl std::fmt::Display for BootstrapNotice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoConfigurationPath => {
                formatter.write_str("no configuration path is available; using built-in defaults")
            }
            Self::MissingConfigurationFile(path) => write!(
                formatter,
                "no configuration file at {}; using built-in defaults",
                path.display()
            ),
        }
    }
}

/// Configuration and settings resolved by [`load_configuration`].
pub struct LoadedConfiguration {
    config: UserConfig,
    config_path: Option<PathBuf>,
    settings: EffectiveSettings,
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    managed_config: Option<WindowsConfigStore>,
    notices: Vec<BootstrapNotice>,
}

impl LoadedConfiguration {
    /// Returns the loaded user configuration document.
    #[must_use]
    pub fn config(&self) -> &UserConfig {
        &self.config
    }

    /// Returns the path the user configuration was read from, when one was
    /// selected. A missing file still reports its resolved path.
    #[must_use]
    pub fn config_path(&self) -> Option<&Path> {
        self.config_path.as_deref()
    }

    /// Returns the effective operational settings.
    #[must_use]
    pub fn settings(&self) -> &EffectiveSettings {
        &self.settings
    }

    /// Takes the startup notices so the caller can report each one.
    pub fn take_notices(&mut self) -> Vec<BootstrapNotice> {
        std::mem::take(&mut self.notices)
    }

    /// Takes the managed Windows configuration store, when one was loaded.
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    pub fn take_managed_configuration(&mut self) -> Option<WindowsConfigStore> {
        self.managed_config.take()
    }
}

/// Production launch options after CLI, settings, and defaults are combined.
pub struct ResolvedLaunch {
    pub config: UserConfig,
    pub config_path: Option<PathBuf>,
    pub settings: EffectiveSettings,
    pub port: u16,
    pub tools_real: bool,
    pub strict_tools: bool,
    pub tools_root: Option<String>,
    pub auth_token_env: Option<String>,
    pub session_store: Option<String>,
    pub execution: ExecutionMode,
    pub gateway_image: Option<String>,
    pub workload_image: Option<String>,
    pub benchmark_pilot: bool,
    pub windows_beta: bool,
    pub project_catalog: ProjectCatalog,
    pub projects_path: Option<PathBuf>,
}

/// An opened, explicitly selected session store.
pub struct OpenedSessionStore {
    /// Handle attached to each subsequently created runtime.
    pub handle: SessionStoreHandle,
    /// Store directory used for adjacent session-project bindings.
    pub directory: String,
}

/// Typed bootstrap failure. The caller maps each variant to its established
/// diagnostic stream, message, and exit status.
#[derive(Debug)]
pub enum BootstrapError {
    /// The configuration file exists but cannot be loaded.
    Configuration { error: ConfigError, path: PathBuf },
    /// Operational settings are invalid. Missing-configuration notices were
    /// already collected before this failure.
    InvalidOperationalSettings {
        error: ConfigError,
        notices: Vec<BootstrapNotice>,
    },
    /// Windows Beta requires real strict tools and an explicit project.
    WindowsBetaRequiresStrictStartupProject,
    /// The Windows provider configuration needs a valid absolute project.
    WindowsProviderConfigurationNeedsStartupProject,
    /// The startup project cannot be bound for Windows configuration.
    WindowsStartupProjectCannotBeBound,
    /// The managed Windows configuration store failed.
    WindowsConfigurationStore { error: ConfigError },
    /// The explicit Windows provider document does not exist.
    WindowsProviderDocumentNotFound,
    /// The explicit Windows provider document cannot be loaded.
    WindowsProviderDocument { error: ConfigError },
    /// The Windows provider document uses a stored credential.
    WindowsProviderConfigurationRequiresEnvironmentCredentials,
    /// The execution, tools, and image combination is invalid.
    InvalidLaunchSelection,
    /// Native Windows only accepts real strict read/list tools.
    WindowsRealToolsRequireStrict,
    /// Native Windows has no session store.
    WindowsSessionStoreUnavailable,
    /// The project catalog cannot be loaded.
    ProjectCatalog { error: ProjectError, path: PathBuf },
    /// Container execution was selected in a local-only build.
    ContainerFeatureDisabled,
    /// A selected container image lacks an immutable digest.
    ContainerImageDigest,
    /// The explicit session store cannot be opened or locked.
    SessionStoreUnavailable,
    /// The automatic directory session store cannot be opened or locked.
    DirectorySessionStoreUnavailable { detail: String },
}

/// Loads the user configuration, selects the operational profile, loads
/// settings, and applies the CLI tool-network override. On native Windows
/// Beta this also binds the deferred managed configuration once the launch
/// selection has been validated.
pub fn load_configuration(request: &LaunchRequest) -> Result<LoadedConfiguration, BootstrapError> {
    let (config, config_path, notices) = load_initial_configuration(request)?;
    let profile = request
        .settings_profile
        .unwrap_or(if request.benchmark_pilot {
            SettingsProfile::Benchmark
        } else {
            SettingsProfile::Server
        });
    let mut settings = match load_settings(
        profile,
        request.base_config.as_deref(),
        &request.config_overlays,
    ) {
        Ok(settings) => settings,
        Err(error) => {
            return Err(BootstrapError::InvalidOperationalSettings { error, notices });
        }
    };
    settings.override_tool_network(request.network_access);
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    let (config, config_path, managed_config) = if request.windows_beta {
        let options = resolve_launch_options(request, settings.launch());
        ensure_windows_beta_selection(request, &options)?;
        if let Some(path) = resolve_path(request.config.as_deref()) {
            (load_windows_provider_document(&path)?, Some(path), None)
        } else {
            let store = windows_config_store(
                options
                    .tools_root
                    .as_deref()
                    .expect("validated startup project"),
            )?;
            let config = store
                .load()
                .map_err(|error| BootstrapError::WindowsConfigurationStore { error })?
                .unwrap_or_else(UserConfig::default_config);
            (config, None, Some(store))
        }
    } else {
        (config, config_path, None)
    };
    #[cfg(not(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    )))]
    let (config, config_path) = (config, config_path);
    Ok(LoadedConfiguration {
        config,
        config_path,
        settings,
        #[cfg(all(
            target_os = "windows",
            target_arch = "x86_64",
            target_env = "msvc",
            feature = "windows-beta"
        ))]
        managed_config,
        notices,
    })
}

fn load_initial_configuration(
    request: &LaunchRequest,
) -> Result<(UserConfig, Option<PathBuf>, Vec<BootstrapNotice>), BootstrapError> {
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    if request.windows_beta {
        // The managed configuration is bound after launch-option resolution,
        // once an explicit startup project has been validated.
        return Ok((UserConfig::default_config(), None, Vec::new()));
    }
    load_user_config(request.config.as_deref())
}

fn load_user_config(
    explicit: Option<&str>,
) -> Result<(UserConfig, Option<PathBuf>, Vec<BootstrapNotice>), BootstrapError> {
    let Some(path) = resolve_path(explicit) else {
        return Ok((
            UserConfig::default_config(),
            None,
            vec![BootstrapNotice::NoConfigurationPath],
        ));
    };
    match load(&path) {
        Ok(Some(config)) => Ok((config, Some(path), Vec::new())),
        Ok(None) => Ok((
            UserConfig::default_config(),
            Some(path.clone()),
            vec![BootstrapNotice::MissingConfigurationFile(path)],
        )),
        Err(error) => Err(BootstrapError::Configuration { error, path }),
    }
}

#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-beta"
))]
fn load_windows_provider_document(source: &std::path::Path) -> Result<UserConfig, BootstrapError> {
    match load(source) {
        Ok(Some(config)) => Ok(config),
        Ok(None) => Err(BootstrapError::WindowsProviderDocumentNotFound),
        Err(error) => Err(BootstrapError::WindowsProviderDocument { error }),
    }
}

#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-beta"
))]
fn windows_config_store(project: &str) -> Result<WindowsConfigStore, BootstrapError> {
    let root = std::path::absolute(project)
        .map_err(|_| BootstrapError::WindowsProviderConfigurationNeedsStartupProject)?;
    if nxa_tools::windows_workspace_read_tools(&root, &nxa_config::ToolsSettings::default())
        .is_err()
    {
        return Err(BootstrapError::WindowsStartupProjectCannotBeBound);
    }
    WindowsConfigStore::open_for_project(&root)
        .map_err(|error| BootstrapError::WindowsConfigurationStore { error })
}

/// Loads, validates, and initializes the managed Windows provider document.
#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-beta"
))]
pub fn initialize_windows_configuration(source: &str, project: &str) -> Result<(), BootstrapError> {
    let config = load_windows_provider_document(std::path::Path::new(source))?;
    if config.providers().iter().any(|provider| {
        matches!(
            &provider.credential,
            nxa_config::CredentialRef::Stored { .. }
        )
    }) {
        return Err(BootstrapError::WindowsProviderConfigurationRequiresEnvironmentCredentials);
    }
    windows_config_store(project)?
        .initialize(&config)
        .map_err(|error| BootstrapError::WindowsConfigurationStore { error })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LaunchOptions {
    port: u16,
    tools_real: bool,
    strict_tools: bool,
    tools_root: Option<String>,
    auth_token_env: Option<String>,
    session_store: Option<String>,
    execution: ExecutionMode,
}

fn resolve_launch_options(
    request: &LaunchRequest,
    launch: &nxa_config::LaunchSettings,
) -> LaunchOptions {
    LaunchOptions {
        port: request.port.or(launch.server_port).unwrap_or(DEFAULT_PORT),
        tools_real: request
            .tools
            .or(launch.server_tools)
            .is_some_and(|mode| mode == ServerToolsMode::Real),
        strict_tools: request.strict_tools || launch.strict_tools.unwrap_or(false),
        tools_root: request
            .tools_root
            .clone()
            .or_else(|| launch.tools_root.clone()),
        auth_token_env: request
            .auth_token_env
            .clone()
            .or_else(|| launch.auth_token_env.clone()),
        session_store: request
            .session_store
            .clone()
            .or_else(|| launch.session_store.clone()),
        execution: request.execution.unwrap_or(match launch.execution {
            Some(ExecutionMode::Container) => ExecutionMode::Container,
            Some(ExecutionMode::Local) | None => ExecutionMode::Local,
        }),
    }
}

fn valid_startup_selection(
    execution: ExecutionMode,
    tools_real: bool,
    strict_tools: bool,
    tools_root: Option<&str>,
    gateway_image: Option<&str>,
    workload_image: Option<&str>,
    benchmark_pilot: bool,
) -> bool {
    if execution == ExecutionMode::Container
        && (!tools_real
            || strict_tools
            || tools_root.is_some_and(str::is_empty)
            || gateway_image.is_none()
            || workload_image.is_none())
    {
        return false;
    }
    if benchmark_pilot && (execution != ExecutionMode::Container || !tools_real || strict_tools) {
        return false;
    }
    !(execution == ExecutionMode::Local && (gateway_image.is_some() || workload_image.is_some()))
}

fn ensure_windows_beta_selection(
    request: &LaunchRequest,
    options: &LaunchOptions,
) -> Result<(), BootstrapError> {
    if request.windows_beta
        && (!options.tools_real
            || !options.strict_tools
            || options.tools_root.is_none()
            || options.execution != ExecutionMode::Local
            || options.session_store.is_some()
            || request.benchmark_pilot)
    {
        return Err(BootstrapError::WindowsBetaRequiresStrictStartupProject);
    }
    Ok(())
}

/// Resolves CLI, settings, and default launch options, applies platform
/// constraints, resolves container images, loads the project catalog, and
/// validates the complete startup selection.
pub fn resolve_launch(
    loaded: &LoadedConfiguration,
    request: &LaunchRequest,
) -> Result<ResolvedLaunch, BootstrapError> {
    let config = loaded.config.clone();
    let config_path = loaded.config_path.clone();
    let settings = loaded.settings.clone();
    let options = resolve_launch_options(request, settings.launch());
    ensure_windows_beta_selection(request, &options)?;
    let gateway_image = request.gateway_image.clone().or_else(|| {
        (options.execution == ExecutionMode::Container)
            .then(|| config.gateway_image().map(str::to_owned))
            .flatten()
    });
    let workload_image = request.workload_image.clone().or_else(|| {
        (options.execution == ExecutionMode::Container)
            .then(|| config.workload_image().map(str::to_owned))
            .flatten()
    });
    if !valid_startup_selection(
        options.execution,
        options.tools_real,
        options.strict_tools,
        options.tools_root.as_deref(),
        gateway_image.as_deref(),
        workload_image.as_deref(),
        request.benchmark_pilot,
    ) {
        return Err(BootstrapError::InvalidLaunchSelection);
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    {
        if options.execution != ExecutionMode::Local
            || request.benchmark_pilot
            || (options.tools_real && !options.strict_tools)
        {
            return Err(BootstrapError::WindowsRealToolsRequireStrict);
        }
        if options.session_store.is_some() {
            return Err(BootstrapError::WindowsSessionStoreUnavailable);
        }
    }
    #[cfg(unix)]
    let projects_path = (options.tools_real && options.execution == ExecutionMode::Local)
        .then(|| config_path.as_ref().map(|path| path_near_config(path)))
        .flatten();
    #[cfg(not(unix))]
    let projects_path = None::<PathBuf>;
    let project_catalog = match projects_path.as_deref() {
        Some(path) => match ProjectCatalog::load(path) {
            Ok(Some(catalog)) => catalog,
            Ok(None) => ProjectCatalog::default(),
            Err(error) => {
                return Err(BootstrapError::ProjectCatalog {
                    error,
                    path: path.to_owned(),
                });
            }
        },
        None => ProjectCatalog::default(),
    };
    #[cfg(not(feature = "container"))]
    if options.execution == ExecutionMode::Container {
        return Err(BootstrapError::ContainerFeatureDisabled);
    }
    #[cfg(feature = "container")]
    if options.execution == ExecutionMode::Container {
        for image in [gateway_image.as_deref(), workload_image.as_deref()] {
            if let Some(image) = image
                && !valid_image_reference(image)
            {
                return Err(BootstrapError::ContainerImageDigest);
            }
        }
    }
    Ok(ResolvedLaunch {
        config,
        config_path,
        settings,
        port: options.port,
        tools_real: options.tools_real,
        strict_tools: options.strict_tools,
        tools_root: options.tools_root,
        auth_token_env: options.auth_token_env,
        session_store: options.session_store,
        execution: options.execution,
        gateway_image,
        workload_image,
        benchmark_pilot: request.benchmark_pilot,
        windows_beta: request.windows_beta,
        project_catalog,
        projects_path,
    })
}

#[cfg(feature = "container")]
fn valid_image_reference(image: &str) -> bool {
    if image.is_empty() || image.bytes().any(|b| b.is_ascii_whitespace() || b == 0) {
        return false;
    }
    if let Some(digest) = image.strip_prefix("sha256:") {
        return digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let (_, digest) = match image.split_once('@') {
        Some(value) => value,
        None => return false,
    };
    digest.starts_with("sha256:")
        && digest.len() == 71
        && digest[7..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Opens the explicitly selected `FileSessionStore` and wraps it for runtimes.
/// The store's single-writer lock is held by the returned handle.
pub fn open_session_store(
    resolved: &ResolvedLaunch,
) -> Result<Option<OpenedSessionStore>, BootstrapError> {
    let Some(directory) = resolved.session_store.as_deref() else {
        return Ok(None);
    };
    let store =
        FileSessionStore::open(directory).map_err(|_| BootstrapError::SessionStoreUnavailable)?;
    Ok(Some(OpenedSessionStore {
        handle: SessionStoreHandle::new(Box::new(store)),
        directory: directory.to_owned(),
    }))
}

/// Opens the automatic directory session store under `directory` and wraps it
/// for runtimes. The store's single-writer lock is held by the returned handle.
pub fn open_directory_session_store(
    directory: &Path,
) -> Result<SessionStoreHandle, BootstrapError> {
    let store = nxa_session::DirectorySessionStore::open(directory).map_err(|error| {
        BootstrapError::DirectorySessionStoreUnavailable {
            detail: error.to_string(),
        }
    })?;
    Ok(SessionStoreHandle::new(Box::new(store)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> LaunchRequest {
        let absent = std::env::temp_dir().join(format!(
            "nxa-bootstrap-absent-config-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        LaunchRequest {
            config: Some(absent.display().to_string()),
            base_config: None,
            config_overlays: Vec::new(),
            network_access: None,
            windows_beta: false,
            port: None,
            tools: None,
            strict_tools: false,
            tools_root: None,
            execution: None,
            gateway_image: None,
            workload_image: None,
            auth_token_env: None,
            benchmark_pilot: false,
            session_store: None,
            settings_profile: None,
        }
    }

    struct Fixture {
        directory: PathBuf,
    }

    impl Fixture {
        fn new(label: &str) -> Self {
            let directory = std::env::temp_dir().join(format!(
                "nxa-bootstrap-{label}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&directory).unwrap();
            Self { directory }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.directory.join(name)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    fn resolve(config: &LaunchRequest) -> Result<ResolvedLaunch, BootstrapError> {
        let loaded = load_configuration(config)?;
        resolve_launch(&loaded, config)
    }

    fn failure(result: Result<ResolvedLaunch, BootstrapError>) -> BootstrapError {
        match result {
            Ok(_) => panic!("expected a bootstrap failure"),
            Err(error) => error,
        }
    }

    #[test]
    fn missing_configuration_is_a_notice_and_invalid_configuration_fails() {
        let fixture = Fixture::new("config");
        let missing = fixture.path("missing.json");
        let mut missing_request = request();
        missing_request.config = Some(missing.display().to_string());
        let mut loaded = load_configuration(&missing_request).unwrap();
        assert_eq!(
            loaded.take_notices(),
            vec![BootstrapNotice::MissingConfigurationFile(missing.clone())]
        );
        assert_eq!(loaded.settings().launch().server_port, Some(DEFAULT_PORT));

        let invalid = fixture.path("invalid.json");
        std::fs::write(&invalid, "not-json").unwrap();
        let mut invalid_request = request();
        invalid_request.config = Some(invalid.display().to_string());
        match load_configuration(&invalid_request) {
            Err(BootstrapError::Configuration { path, .. }) => assert_eq!(path, invalid),
            Ok(_) => panic!("invalid configuration must fail"),
            Err(other) => panic!("expected invalid configuration, got {other:?}"),
        }
    }

    #[test]
    fn settings_profile_override_selects_the_requested_profile() {
        let fixture = Fixture::new("profile");
        let base = fixture.path("base.jsonc");
        std::fs::write(
            &base,
            r#"{"revision":1,"profiles":{"tui":{"runtime":{"max_model_turns_per_run":111}},"server":{"runtime":{"max_model_turns_per_run":222}}}}"#,
        )
        .unwrap();
        let mut config = request();
        config.base_config = Some(base);

        let loaded = load_configuration(&config).unwrap();
        assert_eq!(loaded.settings().limits().max_model_turns_per_run, 222);

        let mut tui = config.clone();
        tui.settings_profile = Some(SettingsProfile::Tui);
        let loaded = load_configuration(&tui).unwrap();
        assert_eq!(loaded.settings().limits().max_model_turns_per_run, 111);

        let mut benchmark = config;
        benchmark.benchmark_pilot = true;
        let loaded = load_configuration(&benchmark).unwrap();
        assert_eq!(loaded.settings().limits().max_model_turns_per_run, 222);
    }

    #[cfg(unix)]
    #[test]
    fn opening_the_directory_session_store_keeps_the_underlying_failure() {
        let fixture = Fixture::new("directory-store");
        let directory = fixture.path("store");
        let first = open_directory_session_store(&directory).unwrap();
        match open_directory_session_store(&directory) {
            Err(BootstrapError::DirectorySessionStoreUnavailable { detail }) => {
                assert!(!detail.is_empty());
            }
            Ok(_) => panic!("the same directory store must not open twice"),
            Err(other) => panic!("expected a locked directory store, got {other:?}"),
        }
        drop(first);
    }

    #[test]
    fn invalid_operational_settings_are_reported() {
        let fixture = Fixture::new("settings");
        let base = fixture.path("base.jsonc");
        std::fs::write(
            &base,
            r#"{"revision":1,"defaults":{"runtime":{"max_tool_calls_per_run":0}}}"#,
        )
        .unwrap();
        let mut config = request();
        config.base_config = Some(base);
        match load_configuration(&config) {
            Err(BootstrapError::InvalidOperationalSettings { .. }) => {}
            Ok(_) => panic!("invalid settings must fail"),
            Err(other) => panic!("expected invalid settings, got {other:?}"),
        }
    }

    #[test]
    fn cli_launch_options_override_settings() {
        let fixture = Fixture::new("launch");
        let base = fixture.path("base.jsonc");
        std::fs::write(
            &base,
            r#"{"revision":1,"defaults":{"launch":{"server_port":9300,"server_tools":"real","strict_tools":true,"tools_root":"configured-root","session_store":"configured-store","auth_token_env":"CONFIG_TOKEN","execution":"local"}}}"#,
        )
        .unwrap();
        let mut configured = request();
        configured.base_config = Some(base.clone());
        let resolved = resolve(&configured).unwrap();
        assert_eq!(resolved.port, 9300);
        assert!(resolved.tools_real);
        assert!(resolved.strict_tools);
        assert_eq!(resolved.tools_root.as_deref(), Some("configured-root"));
        assert_eq!(resolved.auth_token_env.as_deref(), Some("CONFIG_TOKEN"));
        assert_eq!(resolved.session_store.as_deref(), Some("configured-store"));
        assert_eq!(resolved.execution, ExecutionMode::Local);

        let mut explicit = request();
        explicit.base_config = Some(base);
        explicit.port = Some(9400);
        explicit.tools = Some(ServerToolsMode::Fake);
        explicit.tools_root = Some("cli-root".to_owned());
        explicit.auth_token_env = Some("CLI_TOKEN".to_owned());
        explicit.session_store = Some("cli-store".to_owned());
        explicit.execution = Some(ExecutionMode::Local);
        let resolved = resolve(&explicit).unwrap();
        assert_eq!(resolved.port, 9400);
        assert!(!resolved.tools_real);
        assert!(
            resolved.strict_tools,
            "CLI/config strict mode must not be weakened"
        );
        assert_eq!(resolved.tools_root.as_deref(), Some("cli-root"));
        assert_eq!(resolved.auth_token_env.as_deref(), Some("CLI_TOKEN"));
        assert_eq!(resolved.session_store.as_deref(), Some("cli-store"));
        assert_eq!(resolved.execution, ExecutionMode::Local);
    }

    #[test]
    fn invalid_execution_tools_or_image_combination_is_rejected() {
        let mut config = request();
        config.execution = Some(ExecutionMode::Local);
        config.gateway_image = Some(format!("gateway@sha256:{}", "a".repeat(64)));
        match failure(resolve(&config)) {
            BootstrapError::InvalidLaunchSelection => {}
            other => panic!("expected invalid selection, got {other:?}"),
        }

        let mut container = request();
        container.execution = Some(ExecutionMode::Container);
        container.tools = Some(ServerToolsMode::Real);
        container.strict_tools = true;
        container.gateway_image = Some(format!("gateway@sha256:{}", "a".repeat(64)));
        container.workload_image = Some(format!("worker@sha256:{}", "b".repeat(64)));
        match failure(resolve(&container)) {
            BootstrapError::InvalidLaunchSelection => {}
            other => panic!("expected invalid selection, got {other:?}"),
        }
    }

    #[cfg(not(feature = "container"))]
    #[test]
    fn container_mode_requires_the_container_feature() {
        let mut config = request();
        config.execution = Some(ExecutionMode::Container);
        config.tools = Some(ServerToolsMode::Real);
        config.gateway_image = Some(format!("gateway@sha256:{}", "a".repeat(64)));
        config.workload_image = Some(format!("worker@sha256:{}", "b".repeat(64)));
        match failure(resolve(&config)) {
            BootstrapError::ContainerFeatureDisabled => {}
            other => panic!("expected disabled container feature, got {other:?}"),
        }
    }

    #[cfg(feature = "container")]
    #[test]
    fn container_images_require_an_immutable_sha256_digest() {
        let mut config = request();
        config.execution = Some(ExecutionMode::Container);
        config.tools = Some(ServerToolsMode::Real);
        config.gateway_image = Some("gateway:latest".to_owned());
        config.workload_image = Some(format!("worker@sha256:{}", "b".repeat(64)));
        match failure(resolve(&config)) {
            BootstrapError::ContainerImageDigest => {}
            other => panic!("expected an image digest failure, got {other:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn opening_the_same_session_store_twice_reports_a_lock_failure() {
        let fixture = Fixture::new("store");
        let mut config = request();
        config.session_store = Some(fixture.path("store").display().to_string());
        let resolved = resolve(&config).unwrap();
        let first = open_session_store(&resolved).unwrap();
        assert!(first.is_some());
        match open_session_store(&resolved) {
            Err(BootstrapError::SessionStoreUnavailable) => {}
            Ok(_) => panic!("the same store must not open twice"),
            Err(other) => panic!("expected a locked store, got {other:?}"),
        }
        assert!(first.is_some());
    }
}
