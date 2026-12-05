//! `nxa-server` binary: loopback HTTP frontend for the agent runtime.
//!
//! Binds `127.0.0.1` only. Real tools/providers require bearer authentication;
//! only the fake demo may run unauthenticated. Sessions created
//! without a provider selection serve scripted fakes; sessions bound to
//! a configured provider use the real OpenAI-compatible adapter.
//! Do not expose this server to a network.

#![forbid(unsafe_code)]

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use nxa_config::{UserConfig, load, resolve_path};
use nxa_server::projects::ProjectCatalog;
#[cfg(unix)]
use nxa_server::projects::path_near_config;
use nxa_server::{Server, ToolsMode};

/// Default loopback port.
const DEFAULT_PORT: u16 = 8471;
#[cfg(test)]
const BENCHMARK_MAX_MODEL_TURNS: u32 = 500;
#[cfg(test)]
const BENCHMARK_MAX_TOOL_CALLS: u32 = 4_096;
#[cfg(test)]
const BENCHMARK_MAX_TOOL_CALLS_PER_TURN: u32 = 64;
#[cfg(test)]
const BENCHMARK_TOOL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60 * 60);

#[cfg(test)]
fn server_runtime_limits() -> nxa_core::Limits {
    nxa_config::SettingsProfile::Server.default_limits()
}
#[cfg(test)]
const BENCHMARK_RETAINED_CONTEXT_ITEMS: usize = 8_192;
/// Maximum simultaneously serviced sockets; excess connections are closed
/// immediately instead of creating another unbounded thread.
const MAX_CONNECTIONS: usize = 64;

fn usage() -> ! {
    eprintln!(
        "usage: nxa-server [--port N] [--config PATH] [--base-config PATH] [--config-overlay PATH ...] [--check-config|--print-effective-config] [--session-store DIRECTORY] [--tools fake|real] [--tools-root PATH] [--strict-tools] [--network enabled|disabled] [--execution local|container] [--gateway-image IMAGE@sha256:DIGEST] [--container-image IMAGE@sha256:DIGEST] [--benchmark-pilot] [--auth-token-env NAME] [--help]"
    );
    eprintln!("  Serves the M0 test-only demo API on 127.0.0.1:N (default {DEFAULT_PORT}).");
    eprintln!("  --config overrides NXA_CONFIG and the platform config path.");
    eprintln!(
        "  --base-config and repeatable --config-overlay select operational settings layers; NXA_BASE_CONFIG overrides the machine base."
    );
    eprintln!(
        "  --check-config validates all selected config; --print-effective-config prints resolved operational settings."
    );
    #[cfg(unix)]
    eprintln!(
        "  --session-store opts into private original-source and tool-operation records in a dedicated directory; no session restore API."
    );
    eprintln!("  --benchmark-pilot enables isolated benchmark execution requirements.");
    eprintln!(
        "  --auth-token-env reads a 64-hex-character bearer token from the named environment variable."
    );
    #[cfg(unix)]
    eprintln!(
        "  --tools real executes filesystem tools and sandboxed host_exec with --tools-root as the project (default: working directory);"
    );
    #[cfg(unix)]
    eprintln!(
        "  real tools default to development mode; --strict-tools requires approval for writes/exec. Fake tools touch no real files."
    );
    #[cfg(not(unix))]
    eprintln!(
        "  Windows: --tools real --strict-tools enables project-local read/list only. Development, container, and --session-store are unavailable."
    );
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    eprintln!(
        "  --windows-beta explicitly adds approval-gated MXC commands to a strict startup project. NTFS hard-link isolation is not guaranteed."
    );
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    eprintln!(
        "  --initialize-windows-config FILE --tools-root PATH saves the first private provider/model document without replacing existing configuration."
    );
    #[cfg(feature = "container")]
    eprintln!(
        "  container mode requires --tools real and both immutable image references; --tools-root defaults to the current directory. Isolation is unvalidated."
    );
    #[cfg(not(feature = "container"))]
    eprintln!("  container mode requires a build with --features container.");
    std::process::exit(2);
}

/// CLI outcome: run with a port, or print usage and exit. Splitting the
/// decision from the exit keeps every rejection path unit-testable.
// The startup parser constructs this once; boxing its owned arguments would
// add allocation without reducing any steady-state footprint.
#[allow(clippy::large_enum_variant)]
enum CliAction {
    /// Serve on this loopback port with this optional explicit config path
    /// and tool wiring.
    Run {
        network_access: Option<bool>,
        windows_beta: bool,
        port: Option<u16>,
        config: Option<String>,
        tools: Option<nxa_config::ServerToolsMode>,
        tools_root: Option<String>,
        strict_tools: bool,
        execution: Option<ExecutionMode>,
        gateway_image: Option<String>,
        workload_image: Option<String>,
        auth_token_env: Option<String>,
        benchmark_pilot: bool,
        session_store: Option<String>,
        base_config: Option<PathBuf>,
        config_overlays: Vec<PathBuf>,
        check_config: bool,
        print_effective_config: bool,
    },
    /// Print usage and exit 2.
    Usage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExecutionMode {
    Local,
    Container,
}

fn parse_args(argv: &[String]) -> CliAction {
    let mut network_access = None;
    let mut windows_beta = false;
    let mut port = None;
    let mut config: Option<String> = None;
    let mut tools = None;
    let mut tools_root: Option<String> = None;
    let mut strict_tools = false;
    let mut execution = None;
    let mut gateway_image = None;
    let mut workload_image = None;
    let mut auth_token_env = None;
    let mut benchmark_pilot = false;
    let mut session_store = None;
    let mut base_config = None;
    let mut config_overlays = Vec::new();
    let mut check_config = false;
    let mut print_effective_config = false;
    let mut args = argv.iter().skip(1).peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return CliAction::Usage,
            "--strict-tools" => strict_tools = true,
            "--windows-beta" => {
                if windows_beta
                    || !cfg!(all(
                        target_os = "windows",
                        target_arch = "x86_64",
                        target_env = "msvc",
                        feature = "windows-beta"
                    ))
                {
                    return CliAction::Usage;
                }
                windows_beta = true;
            }
            "--network" => {
                if network_access.is_some() {
                    return CliAction::Usage;
                }
                let Some(enabled) = args
                    .next()
                    .and_then(|value| nxa_config::parse_tool_network(value))
                else {
                    return CliAction::Usage;
                };
                network_access = Some(enabled);
            }
            "--session-store" => {
                if session_store.is_some() {
                    return CliAction::Usage;
                }
                session_store = match args.next() {
                    Some(value) if !value.is_empty() && !value.starts_with("--") => {
                        Some(value.clone())
                    }
                    _ => return CliAction::Usage,
                };
            }
            "--benchmark-pilot" => {
                if benchmark_pilot {
                    return CliAction::Usage;
                }
                benchmark_pilot = true;
            }
            "--execution" => {
                if execution.is_some() {
                    return CliAction::Usage;
                }
                execution = match args.next().map(String::as_str) {
                    Some("local") => Some(ExecutionMode::Local),
                    Some("container") => Some(ExecutionMode::Container),
                    _ => return CliAction::Usage,
                };
            }
            "--gateway-image" => {
                if gateway_image.is_some() {
                    return CliAction::Usage;
                }
                gateway_image = match args.next() {
                    Some(value) if !value.is_empty() => Some(value.clone()),
                    _ => return CliAction::Usage,
                };
            }
            "--container-image" => {
                if workload_image.is_some() {
                    return CliAction::Usage;
                }
                workload_image = match args.next() {
                    Some(value) if !value.is_empty() => Some(value.clone()),
                    _ => return CliAction::Usage,
                };
            }
            "--auth-token-env" => match args.next() {
                Some(value) if !value.is_empty() => auth_token_env = Some(value.clone()),
                _ => return CliAction::Usage,
            },
            "--port" => match args.next().and_then(|value| value.parse().ok()) {
                Some(value) => port = Some(value),
                None => return CliAction::Usage,
            },
            // An explicit empty value is accepted as a path the resolver
            // then rejects, rather than being silently dropped here: one
            // layer owns path precedence.
            "--config" => match args.next() {
                Some(value) => config = Some(value.clone()),
                None => return CliAction::Usage,
            },
            "--base-config" => {
                if base_config.is_some() {
                    return CliAction::Usage;
                }
                base_config = match args.next() {
                    Some(value) if !value.is_empty() && !value.starts_with("--") => {
                        Some(PathBuf::from(value))
                    }
                    _ => return CliAction::Usage,
                };
            }
            "--config-overlay" => match args.next() {
                Some(value) if !value.is_empty() && !value.starts_with("--") => {
                    config_overlays.push(PathBuf::from(value));
                }
                _ => return CliAction::Usage,
            },
            "--check-config" => check_config = true,
            "--print-effective-config" => print_effective_config = true,
            "--tools" => match args.next().map(String::as_str) {
                Some("real") => tools = Some(nxa_config::ServerToolsMode::Real),
                Some("fake") => tools = Some(nxa_config::ServerToolsMode::Fake),
                _ => return CliAction::Usage,
            },
            "--tools-root" => match args.next() {
                Some(value) => tools_root = Some(value.clone()),
                None => return CliAction::Usage,
            },
            _ => return CliAction::Usage,
        }
    }
    CliAction::Run {
        network_access,
        windows_beta,
        port,
        config,
        tools,
        tools_root,
        strict_tools,
        execution,
        gateway_image,
        workload_image,
        auth_token_env,
        benchmark_pilot,
        session_store,
        base_config,
        config_overlays,
        check_config,
        print_effective_config,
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

struct ServerLaunchOptions {
    port: u16,
    tools_real: bool,
    strict_tools: bool,
    tools_root: Option<String>,
    auth_token_env: Option<String>,
    session_store: Option<String>,
    execution: ExecutionMode,
}

struct CliLaunchOptions {
    port: Option<u16>,
    tools: Option<nxa_config::ServerToolsMode>,
    strict_tools: bool,
    tools_root: Option<String>,
    auth_token_env: Option<String>,
    session_store: Option<String>,
    execution: Option<ExecutionMode>,
}

fn resolve_launch_options(
    cli: CliLaunchOptions,
    launch: &nxa_config::LaunchSettings,
) -> ServerLaunchOptions {
    ServerLaunchOptions {
        port: cli.port.or(launch.server_port).unwrap_or(DEFAULT_PORT),
        tools_real: cli
            .tools
            .or(launch.server_tools)
            .is_some_and(|mode| mode == nxa_config::ServerToolsMode::Real),
        strict_tools: cli.strict_tools || launch.strict_tools.unwrap_or(false),
        tools_root: cli.tools_root.or_else(|| launch.tools_root.clone()),
        auth_token_env: cli.auth_token_env.or_else(|| launch.auth_token_env.clone()),
        session_store: cli.session_store.or_else(|| launch.session_store.clone()),
        execution: cli.execution.unwrap_or(match launch.execution {
            Some(nxa_config::ExecutionMode::Container) => ExecutionMode::Container,
            Some(nxa_config::ExecutionMode::Local) | None => ExecutionMode::Local,
        }),
    }
}

/// Loads the user configuration at startup.
///
/// A missing file is not an error: the server starts on
/// [`UserConfig::default_config`] and simply has no configured selection
/// until the file appears. A file that exists but cannot be parsed is a
/// hard startup failure with a nonzero exit: serving with silent defaults
/// would let a user believe a provider is configured when it is not.
fn load_user_config(explicit: Option<&str>) -> (UserConfig, Option<PathBuf>) {
    let Some(path) = resolve_path(explicit) else {
        eprintln!("nxa-server: no configuration path is available; using built-in defaults");
        return (UserConfig::default_config(), None);
    };
    match load(&path) {
        Ok(Some(config)) => (config, Some(path)),
        Ok(None) => {
            eprintln!(
                "nxa-server: no configuration file at {}; using built-in defaults",
                path.display()
            );
            (UserConfig::default_config(), Some(path))
        }
        Err(error) => {
            eprintln!("nxa-server: {error} ({})", path.display());
            std::process::exit(1);
        }
    }
}

#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-beta"
))]
fn windows_config_store(project: &str) -> nxa_config::WindowsConfigStore {
    let root = std::path::absolute(project).unwrap_or_else(|_| {
        eprintln!("nxa-server: Windows provider configuration needs a valid startup project");
        std::process::exit(2);
    });
    if nxa_tools::windows_workspace_read_tools(&root, &nxa_config::ToolsSettings::default())
        .is_err()
    {
        eprintln!("nxa-server: startup project cannot be bound for Windows provider configuration");
        std::process::exit(2);
    }
    nxa_config::WindowsConfigStore::open_for_project(&root).unwrap_or_else(|error| {
        eprintln!("nxa-server: {error}");
        std::process::exit(1);
    })
}

#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-beta"
))]
fn load_windows_provider_document(source: &std::path::Path) -> UserConfig {
    match load(source) {
        Ok(Some(config)) => config,
        Ok(None) => {
            eprintln!("nxa-server: explicit Windows provider document was not found");
            std::process::exit(1);
        }
        Err(error) => {
            eprintln!("nxa-server: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-beta"
))]
fn initialize_windows_config(source: &str, project: &str) {
    let config = load_windows_provider_document(std::path::Path::new(source));
    if config.providers().iter().any(|provider| {
        matches!(
            &provider.credential,
            nxa_config::CredentialRef::Stored { .. }
        )
    }) {
        eprintln!(
            "nxa-server: Windows provider configuration requires environment credential references"
        );
        std::process::exit(2);
    }
    windows_config_store(project)
        .initialize(&config)
        .unwrap_or_else(|error| {
            eprintln!("nxa-server: {error}");
            std::process::exit(1);
        });
    println!("Initialized private Windows provider configuration.");
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    if let [_, flag, source, root_flag, project] = argv.as_slice()
        && flag == "--initialize-windows-config"
        && root_flag == "--tools-root"
    {
        initialize_windows_config(source, project);
        return;
    }
    if let [_, flag, path] = argv.as_slice()
        && flag == "--check-project-root"
    {
        let path = std::path::Path::new(path);
        #[cfg(unix)]
        let valid = nxa_server::projects::validate_project_root(path).is_ok();
        #[cfg(not(unix))]
        let valid =
            nxa_tools::windows_workspace_read_tools(path, &nxa_config::ToolsSettings::default())
                .is_ok();
        if !valid {
            eprintln!("nxa-server: project directory is unavailable or is not an allowed root");
            std::process::exit(2);
        }
        return;
    }
    let (
        network_access,
        windows_beta,
        port,
        explicit_config,
        tools,
        tools_root,
        strict_tools,
        execution,
        gateway_image,
        workload_image,
        auth_token_env,
        benchmark_pilot,
        session_store,
        base_config,
        config_overlays,
        check_config,
        print_effective_config,
    ) = match parse_args(&argv) {
        CliAction::Run {
            network_access,
            windows_beta,
            port,
            config,
            tools,
            tools_root,
            strict_tools,
            execution,
            gateway_image,
            workload_image,
            auth_token_env,
            benchmark_pilot,
            session_store,
            base_config,
            config_overlays,
            check_config,
            print_effective_config,
        } => (
            network_access,
            windows_beta,
            port,
            config,
            tools,
            tools_root,
            strict_tools,
            execution,
            gateway_image,
            workload_image,
            auth_token_env,
            benchmark_pilot,
            session_store,
            base_config,
            config_overlays,
            check_config,
            print_effective_config,
        ),
        CliAction::Usage => usage(),
    };
    #[cfg(not(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    )))]
    let (config, path) = load_user_config(explicit_config.as_deref());
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    let file_config = (!windows_beta).then(|| load_user_config(explicit_config.as_deref()));
    let settings_profile = if benchmark_pilot {
        nxa_config::SettingsProfile::Benchmark
    } else {
        nxa_config::SettingsProfile::Server
    };
    let mut settings =
        nxa_config::load_settings(settings_profile, base_config.as_deref(), &config_overlays)
            .unwrap_or_else(|error| {
                eprintln!("nxa-server: invalid operational settings ({error})");
                std::process::exit(2);
            });
    settings.override_tool_network(network_access);
    let print_config_check = || {
        if check_config {
            println!("Configuration is valid.");
            std::process::exit(0);
        }
        if print_effective_config {
            println!("{}", nxa_config::settings_json(&settings));
            std::process::exit(0);
        }
    };
    #[cfg(not(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    )))]
    print_config_check();
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    if file_config.is_some() {
        print_config_check();
    }
    let ServerLaunchOptions {
        port,
        tools_real,
        strict_tools,
        tools_root,
        auth_token_env,
        session_store,
        execution,
    } = resolve_launch_options(
        CliLaunchOptions {
            port,
            tools,
            strict_tools,
            tools_root,
            auth_token_env,
            session_store,
            execution,
        },
        settings.launch(),
    );
    if windows_beta
        && (!tools_real
            || !strict_tools
            || tools_root.is_none()
            || execution != ExecutionMode::Local
            || session_store.is_some()
            || benchmark_pilot)
    {
        eprintln!(
            "nxa-server: Windows Beta requires --tools real --strict-tools and an explicit startup project"
        );
        std::process::exit(2);
    }
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    let (config, path, managed_config) = match file_config {
        Some((config, path)) => (config, path, None),
        None => {
            if let Some(path) = resolve_path(explicit_config.as_deref()) {
                let config = load_windows_provider_document(&path);
                print_config_check();
                (config, Some(path), None)
            } else {
                let store =
                    windows_config_store(tools_root.as_deref().expect("validated startup project"));
                let config = store.load().unwrap_or_else(|error| {
                    eprintln!("nxa-server: {error}");
                    std::process::exit(1);
                });
                print_config_check();
                (
                    config.unwrap_or_else(UserConfig::default_config),
                    None,
                    Some(store),
                )
            }
        }
    };
    let gateway_image = gateway_image.or_else(|| {
        (execution == ExecutionMode::Container)
            .then(|| config.gateway_image().map(str::to_owned))
            .flatten()
    });
    let workload_image = workload_image.or_else(|| {
        (execution == ExecutionMode::Container)
            .then(|| config.workload_image().map(str::to_owned))
            .flatten()
    });
    if !valid_startup_selection(
        execution,
        tools_real,
        strict_tools,
        tools_root.as_deref(),
        gateway_image.as_deref(),
        workload_image.as_deref(),
        benchmark_pilot,
    ) {
        usage();
    }
    #[cfg(not(unix))]
    {
        if execution != ExecutionMode::Local || benchmark_pilot || (tools_real && !strict_tools) {
            eprintln!(
                "nxa-server: Windows real tools require --tools real --strict-tools (read/list only)"
            );
            std::process::exit(2);
        }
        if session_store.is_some() {
            eprintln!("nxa-server: --session-store is unavailable in the Windows native server");
            std::process::exit(2);
        }
    }
    #[cfg(unix)]
    let projects_path = (tools_real && execution == ExecutionMode::Local)
        .then(|| path.as_ref().map(|path| path_near_config(path)))
        .flatten();
    #[cfg(not(unix))]
    let projects_path = None::<PathBuf>;
    let project_catalog = match projects_path.as_deref() {
        Some(path) => match ProjectCatalog::load(path) {
            Ok(Some(catalog)) => catalog,
            Ok(None) => ProjectCatalog::default(),
            Err(error) => {
                eprintln!("nxa-server: {error} ({})", path.display());
                std::process::exit(1);
            }
        },
        None => ProjectCatalog::default(),
    };
    #[cfg(not(feature = "container"))]
    let _ = (&gateway_image, &workload_image);
    #[cfg(not(feature = "container"))]
    if execution == ExecutionMode::Container {
        eprintln!(
            "nxa-server: container execution is not enabled; rebuild with --features container"
        );
        std::process::exit(2);
    }
    #[cfg(feature = "container")]
    if execution == ExecutionMode::Container {
        for image in [gateway_image.as_deref(), workload_image.as_deref()] {
            if let Some(image) = image
                && nxa_container::validate_image_reference(image).is_err()
            {
                eprintln!("nxa-server: container images must use immutable sha256 digests");
                std::process::exit(2);
            }
        }
    }
    let needs_auth = tools_real || !config.providers().is_empty();
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    let (windows_desktop_handoff, wants_webview_profile) =
        match std::env::var("NXA_WINDOWS_DESKTOP_HANDOFF").as_deref() {
            Ok("1") => (true, false),
            Ok("2") => (true, true),
            _ => (false, false),
        };
    let env_token = || match auth_token_env.as_deref() {
        Some(name) => match std::env::var(name) {
            Ok(value) => match nxa_server::server::validate_auth_token(&value) {
                Ok(()) => Some(value),
                Err(error) => {
                    eprintln!("nxa-server: invalid bearer credential ({error})");
                    std::process::exit(1);
                }
            },
            Err(_) => {
                eprintln!("nxa-server: authentication environment variable is unavailable");
                std::process::exit(1);
            }
        },
        None if needs_auth => {
            eprintln!("nxa-server: real tools/providers require --auth-token-env");
            std::process::exit(1);
        }
        None => None,
    };
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    let token = if windows_desktop_handoff {
        use std::io::Read;

        if port != 0 || auth_token_env.is_some() {
            eprintln!(
                "nxa-server: Windows desktop handoff requires an ephemeral port and private stdin credential"
            );
            std::process::exit(2);
        }
        let mut credential = [0; 64];
        if std::io::stdin().lock().read_exact(&mut credential).is_err()
            || !credential.iter().all(u8::is_ascii_hexdigit)
        {
            eprintln!("nxa-server: Windows desktop handoff credential is missing or invalid");
            std::process::exit(1);
        }
        Some(String::from_utf8(credential.to_vec()).expect("verified ASCII"))
    } else {
        env_token()
    };
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")))]
    let token = env_token();
    let session_store = session_store.map(|directory| {
        let store = nxa_session::FileSessionStore::open(&directory).unwrap_or_else(|_| {
            eprintln!("nxa-server: cannot open session store");
            std::process::exit(1);
        });
        (
            nxa_runtime::SessionStoreHandle::new(Box::new(store)),
            directory,
        )
    });
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|error| {
        eprintln!("nxa-server: cannot bind 127.0.0.1:{port} ({error})");
        std::process::exit(1);
    });
    let port = listener.local_addr().map_or(port, |address| address.port());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()
        .unwrap_or_else(|error| {
            eprintln!("nxa-server: executor failed to start ({error})");
            std::process::exit(1);
        });
    let mut server = Server::new(runtime.handle().clone());
    #[cfg(unix)]
    let desktop_launcher =
        std::env::var_os("NXA_DESKTOP_LAUNCHER").is_some_and(|value| value == "1");
    #[cfg(unix)]
    if desktop_launcher {
        server.set_desktop_launcher();
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    if windows_beta && windows_desktop_handoff {
        server.set_desktop_launcher();
    }
    if let Err(error) = server.set_limits(settings.limits()) {
        eprintln!("nxa-server: invalid runtime limits ({error})");
        std::process::exit(2);
    }
    if let Err(error) = server.set_provider_settings(settings.provider()) {
        eprintln!("nxa-server: invalid provider settings ({error})");
        std::process::exit(2);
    }
    if let Err(error) = server.set_server_settings(settings.server()) {
        eprintln!("nxa-server: invalid server settings ({error})");
        std::process::exit(2);
    }
    if let Err(error) = server.set_tools_settings(settings.tools()) {
        eprintln!("nxa-server: invalid tool settings ({error})");
        std::process::exit(2);
    }
    if let Some((store, directory)) = session_store {
        server.set_session_store(store);
        if server
            .load_session_projects(std::path::Path::new(&directory))
            .is_err()
        {
            eprintln!("nxa-server: cannot open session project bindings");
            std::process::exit(1);
        }
    }
    server.set_projects(project_catalog, projects_path);
    if benchmark_pilot {
        eprintln!(
            "nxa-server: finite benchmark pilot limits enabled ({} turns, {} tool calls, {} seconds, {} seconds per tool)",
            settings.limits().max_model_turns_per_run,
            settings.limits().max_tool_calls_per_run,
            settings.limits().run_duration.as_secs(),
            settings.limits().per_tool_timeout.as_secs(),
        );
    }
    if let Some(token) = token.as_deref()
        && let Err(error) = server.set_auth_token(token)
    {
        eprintln!("nxa-server: invalid bearer credential ({error})");
        std::process::exit(1);
    }
    // The banner describes the default wiring, not every session: tools
    // follow the startup mode, while each session's provider is chosen at
    // creation (unbound sessions serve the demo script, bound sessions use
    // the real adapter). Reporting only the provider count keeps operator
    // output free of configuration values. Counted before `set_config`
    // moves the document into the server.
    let configured = config.providers().len();
    server.set_config(config, path);
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "windows-beta"
    ))]
    if let Some(store) = managed_config {
        server.set_windows_config_store(store);
    }
    let providers = if configured == 0 {
        "no configured providers (all sessions serve the demo script)".to_owned()
    } else {
        format!("{configured} configured provider(s) available for bound sessions")
    };
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    let mut webview_profile = None;
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    if wants_webview_profile && !tools_real {
        eprintln!("nxa-server: the desktop workspace requires a real project");
        std::process::exit(2);
    }
    if tools_real {
        #[cfg(unix)]
        eprintln!(
            "nxa-server: tool network {} ({execution:?}; filesystem and approvals unchanged)",
            if settings.tools().network_access {
                "enabled"
            } else {
                "disabled"
            }
        );
        // Fail fast on an unreadable jail: a missing default working
        // directory and an explicit bad root are both startup errors.
        let root = tools_root.unwrap_or_else(|| ".".to_owned());
        #[cfg(unix)]
        let root = if desktop_launcher {
            nxa_server::projects::validate_project_root(std::path::Path::new(&root)).unwrap_or_else(
                |_| {
                    eprintln!("nxa-server: desktop project directory is not an allowed root");
                    std::process::exit(2);
                },
            )
        } else {
            PathBuf::from(root)
        };
        #[cfg(not(unix))]
        let root = std::path::absolute(&root).unwrap_or_else(|_| {
            eprintln!("nxa-server: Windows project directory must be an absolute NTFS path");
            std::process::exit(2);
        });
        let mode = match execution {
            ExecutionMode::Local if strict_tools => ToolsMode::RealFiles { root: root.clone() },
            ExecutionMode::Local => ToolsMode::Development { root: root.clone() },
            ExecutionMode::Container => {
                #[cfg(feature = "container")]
                {
                    let canonical_root = std::fs::canonicalize(&root).unwrap_or_else(|error| {
                        eprintln!("nxa-server: container workspace is unusable ({error})");
                        std::process::exit(1);
                    });
                    ToolsMode::Container {
                        root: canonical_root,
                        gateway_image: gateway_image
                            .expect("container mode requires gateway image"),
                        workload_image: workload_image
                            .expect("container mode requires workload image"),
                    }
                }
                #[cfg(not(feature = "container"))]
                unreachable!("container mode rejected for local-only build")
            }
        };
        if let Err(error) = server.set_tools_mode(mode) {
            eprintln!(
                "nxa-server: real tool root is unusable ({error}): {}",
                root.display()
            );
            std::process::exit(1);
        }
        #[cfg(all(
            target_os = "windows",
            target_arch = "x86_64",
            target_env = "msvc",
            feature = "windows-beta"
        ))]
        if windows_beta {
            eprintln!(
                "nxa-server: Windows Beta commands use path-based isolation; NTFS hard links are not isolated by object."
            );
            if let Err(error) = server.enable_windows_beta() {
                eprintln!("nxa-server: Windows Beta command setup failed ({error})");
                std::process::exit(1);
            }
            if windows_desktop_handoff {
                let store = nxa_session::WindowsSessionStore::open_for_project(&root)
                    .unwrap_or_else(|error| {
                        eprintln!(
                            "nxa-server: Windows desktop history could not be opened ({error})"
                        );
                        std::process::exit(1);
                    });
                if let Err(error) = server.set_windows_session_store(store) {
                    eprintln!("nxa-server: Windows desktop history could not be bound ({error})");
                    std::process::exit(1);
                }
            }
        }
        #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
        if wants_webview_profile {
            webview_profile = Some(
                nxa_windows::app_data::AppData::open_for_project(&root)
                    .and_then(|app| app.open_webview_profile())
                    .unwrap_or_else(|_| {
                        eprintln!("nxa-server: cannot open the private WebView2 profile");
                        std::process::exit(1);
                    }),
            );
        }
        #[cfg(unix)]
        if execution == ExecutionMode::Container {
            eprintln!(
                "SECURITY WARNING: container isolation is not validated on native Linux; workspace is live-mounted and public egress/host-LAN-metadata denial are unverified."
            );
            eprintln!(
                "nxa-server loopback API on 127.0.0.1:{port} (container tools at {}, {providers}, authenticated; never expose)",
                root.display()
            );
        } else {
            eprintln!(
                "nxa-server loopback API on 127.0.0.1:{port} (real tools at {}, strict={strict_tools}, {providers}, authenticated; never expose)",
                root.display()
            );
        }
        #[cfg(not(unix))]
        {
            let tool_mode = if windows_beta {
                if windows_desktop_handoff {
                    "Windows Beta MXC commands (automatic in the selected project)"
                } else {
                    "Windows Beta MXC commands (approval required)"
                }
            } else {
                "Windows project read/list only"
            };
            eprintln!(
                "nxa-server loopback API on 127.0.0.1:{port} ({tool_mode}, {providers}, authenticated; never expose)"
            );
        }
    } else {
        eprintln!(
            "nxa-server M0 TEST-ONLY demo: loopback API on 127.0.0.1:{port} (scripted fakes by default, {providers}, {}; never expose)",
            if token.is_some() {
                "authenticated"
            } else {
                "test-only unauthenticated demo"
            }
        );
    }
    eprintln!("nxa-server: embedded web client at http://127.0.0.1:{port}/");
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    if windows_desktop_handoff {
        use std::io::Write;

        // The desktop owner captures this pipe from its own child. There
        // are no credentials or project data in this status record.
        let mut stdout = std::io::stdout().lock();
        let record = match &webview_profile {
            Some((_bound, path)) => match path.to_str() {
                Some(path) if path.len() <= 4096 && !path.chars().any(char::is_control) => {
                    format!("NXA_DESKTOP_READY_V2 {port}\n{path}\n")
                }
                _ => {
                    eprintln!("nxa-server: cannot represent the bound WebView2 profile");
                    std::process::exit(1);
                }
            },
            None => format!("NXA_DESKTOP_READY_V1 {port}\n"),
        };
        if port == 0
            || stdout
                .write_all(record.as_bytes())
                .and_then(|()| stdout.flush())
                .is_err()
        {
            eprintln!("nxa-server: cannot acknowledge Windows desktop startup");
            std::process::exit(1);
        }
    }
    let server = Arc::new(server);
    let cleanup_server = Arc::downgrade(&server);
    let cleanup_interval =
        std::time::Duration::from_secs(settings.server().session_cleanup_interval_seconds);
    let max_connections = settings.server().max_connections;
    thread::spawn(move || {
        loop {
            thread::sleep(cleanup_interval);
            let Some(server) = cleanup_server.upgrade() else {
                break;
            };
            server.cleanup_idle_sessions();
        }
    });
    let connections = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                if !try_acquire_connection(&connections, max_connections) {
                    drop(stream);
                    continue;
                }
                let server = Arc::clone(&server);
                let connections = Arc::clone(&connections);
                let worker_connections = Arc::clone(&connections);
                if let Err(error) = thread::Builder::new()
                    .name("nxa-http-connection".to_owned())
                    .spawn(move || {
                        let _connection = ConnectionGuard(worker_connections);
                        server.handle_connection(stream);
                    })
                {
                    connections.fetch_sub(1, Ordering::AcqRel);
                    eprintln!("nxa-server: connection worker could not start ({error})");
                }
            }
            Err(error) => eprintln!("nxa-server: accept failed ({error})"),
        }
    }
}

fn try_acquire_connection(connections: &AtomicUsize, max_connections: usize) -> bool {
    let mut current = connections.load(Ordering::Acquire);
    loop {
        if current >= max_connections.min(MAX_CONNECTIONS) {
            return false;
        }
        match connections.compare_exchange_weak(
            current,
            current + 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return true,
            Err(observed) => current = observed,
        }
    }
}

struct ConnectionGuard(Arc<AtomicUsize>);

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod cov_main_args {
    //! Coverage for the binary's private argv parser, which no external
    //! caller can reach and which the integration suite never invokes.
    //!
    //! `parse_args` returns instead of exiting, so every branch is
    //! assertable here, including all five rejection paths that `main`
    //! turns into the usage banner plus exit 2.
    //!
    //! Every assertion uses fixed literals with no clock, randomness,
    //! environment, or network access, so the suite is deterministic and
    //! leaves no listening socket behind.

    use super::{
        BENCHMARK_MAX_MODEL_TURNS, BENCHMARK_MAX_TOOL_CALLS, BENCHMARK_MAX_TOOL_CALLS_PER_TURN,
        BENCHMARK_RETAINED_CONTEXT_ITEMS, CliAction, CliLaunchOptions, DEFAULT_PORT, ExecutionMode,
        parse_args, resolve_launch_options, valid_startup_selection,
    };
    use nxa_core::Limits;

    #[test]
    fn tool_network_flag_defaults_and_validation() {
        let argv = |args: &[&str]| {
            std::iter::once("nxa-server")
                .chain(args.iter().copied())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        for (flags, expected) in [
            (vec![], None),
            (vec!["--network", "enabled"], Some(true)),
            (vec!["--network", "disabled", "--strict-tools"], Some(false)),
        ] {
            let CliAction::Run { network_access, .. } = parse_args(&argv(&flags)) else {
                panic!("valid network flag");
            };
            assert_eq!(network_access, expected);
        }
        for flags in [
            vec!["--network"],
            vec!["--network", "false"],
            vec!["--network", "enabled", "--network", "disabled"],
        ] {
            assert!(matches!(parse_args(&argv(&flags)), CliAction::Usage));
        }
    }

    #[test]
    fn windows_beta_flag_is_not_a_default_or_a_non_windows_mode() {
        assert!(matches!(
            parse_args(&argv(&[])),
            CliAction::Run {
                windows_beta: false,
                ..
            }
        ));
        assert_eq!(
            matches!(
                parse_args(&argv(&["--windows-beta"])),
                CliAction::Run {
                    windows_beta: true,
                    ..
                }
            ),
            cfg!(all(
                target_os = "windows",
                target_arch = "x86_64",
                target_env = "msvc",
                feature = "windows-beta"
            ))
        );
        assert!(matches!(
            parse_args(&argv(&["--windows-beta", "--windows-beta"])),
            CliAction::Usage
        ));
    }

    #[test]
    fn connection_admission_stops_at_the_hard_cap_and_reopens_on_release() {
        let active = std::sync::atomic::AtomicUsize::new(super::MAX_CONNECTIONS - 1);
        assert!(super::try_acquire_connection(
            &active,
            super::MAX_CONNECTIONS
        ));
        assert_eq!(
            active.load(std::sync::atomic::Ordering::Acquire),
            super::MAX_CONNECTIONS
        );
        assert!(!super::try_acquire_connection(
            &active,
            super::MAX_CONNECTIONS
        ));
        active.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
        assert!(super::try_acquire_connection(
            &active,
            super::MAX_CONNECTIONS
        ));
    }

    #[test]
    fn configured_connection_admission_reduces_but_never_raises_the_hard_cap() {
        let settings = nxa_config::ServerSettings {
            max_connections: 2,
            ..Default::default()
        };
        let active = std::sync::atomic::AtomicUsize::new(0);
        assert!(super::try_acquire_connection(
            &active,
            settings.max_connections
        ));
        assert!(super::try_acquire_connection(
            &active,
            settings.max_connections
        ));
        assert!(!super::try_acquire_connection(
            &active,
            settings.max_connections
        ));
        active.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
        assert!(super::try_acquire_connection(
            &active,
            settings.max_connections
        ));
        active.store(super::MAX_CONNECTIONS, std::sync::atomic::Ordering::Release);
        assert!(!super::try_acquire_connection(&active, usize::MAX));
    }

    /// Builds the full argv vector a process would receive. `parse_args`
    /// skips element 0 as the program path, so every case must supply that
    /// leading entry; a missing one would shift the first flag out of view.
    fn argv(args: &[&str]) -> Vec<String> {
        std::iter::once("nxa-server")
            .chain(args.iter().copied())
            .map(str::to_string)
            .collect()
    }

    /// Unwraps the `Run` variant, asserting the branch was taken.
    fn run(
        args: &[&str],
    ) -> (
        Option<u16>,
        Option<String>,
        Option<nxa_config::ServerToolsMode>,
        Option<String>,
    ) {
        match parse_args(&argv(args)) {
            CliAction::Run {
                port,
                config,
                tools,
                tools_root,
                ..
            } => (port, config, tools, tools_root),
            CliAction::Usage => panic!("expected a run action for {args:?}"),
        }
    }

    /// The port half of a `Run` variant, for the port-only cases.
    fn port(args: &[&str]) -> u16 {
        run(args).0.unwrap_or(DEFAULT_PORT)
    }

    /// The explicit `--config` value of a `Run` variant.
    fn config(args: &[&str]) -> Option<String> {
        run(args).1
    }

    /// The tool wiring of a `Run` variant: real reads plus optional root.
    fn tools(args: &[&str]) -> (bool, Option<String>) {
        let parsed = run(args);
        (
            parsed.2 == Some(nxa_config::ServerToolsMode::Real),
            parsed.3,
        )
    }

    /// Asserts the parser rejects the flags with usage.
    fn usage(args: &[&str]) {
        assert!(
            matches!(parse_args(&argv(args)), CliAction::Usage),
            "expected usage for {args:?}"
        );
    }

    /// With no flags at all the parser must fall back to the documented
    /// default loopback port rather than guessing or rejecting the empty
    /// command line. An empty argv is included because it exercises the same
    /// "loop body never runs" path as a bare program name.
    #[test]
    fn no_arguments_selects_the_documented_default_port() {
        assert_eq!(port(&[]), DEFAULT_PORT);
        assert_eq!(port(&[]), DEFAULT_PORT);
        // Pin the advertised default so a constant change is a deliberate,
        // reviewable edit rather than a silent contract drift.
        assert_eq!(DEFAULT_PORT, 8471);
    }

    #[test]
    fn cli_values_override_launch_defaults_without_weakening_strict_tools() {
        let launch = nxa_config::LaunchSettings {
            execution: Some(nxa_config::ExecutionMode::Container),
            strict_tools: Some(true),
            tools_root: Some("configured-root".into()),
            server_port: Some(9300),
            server_tools: Some(nxa_config::ServerToolsMode::Real),
            session_store: Some("configured-store".into()),
            auth_token_env: Some("CONFIG_TOKEN".into()),
        };
        let configured = resolve_launch_options(
            CliLaunchOptions {
                port: None,
                tools: None,
                strict_tools: false,
                tools_root: None,
                auth_token_env: None,
                session_store: None,
                execution: None,
            },
            &launch,
        );
        assert_eq!(configured.port, 9300);
        assert!(configured.tools_real);
        assert!(configured.strict_tools);
        assert_eq!(configured.tools_root.as_deref(), Some("configured-root"));
        assert_eq!(configured.auth_token_env.as_deref(), Some("CONFIG_TOKEN"));
        assert_eq!(
            configured.session_store.as_deref(),
            Some("configured-store")
        );
        assert_eq!(configured.execution, ExecutionMode::Container);

        let explicit = resolve_launch_options(
            CliLaunchOptions {
                port: Some(9400),
                tools: Some(nxa_config::ServerToolsMode::Fake),
                strict_tools: false,
                tools_root: Some("cli-root".into()),
                auth_token_env: Some("CLI_TOKEN".into()),
                session_store: Some("cli-store".into()),
                execution: Some(ExecutionMode::Local),
            },
            &launch,
        );
        assert_eq!(explicit.port, 9400);
        assert!(!explicit.tools_real);
        assert!(
            explicit.strict_tools,
            "CLI/config strict mode must not be weakened"
        );
        assert_eq!(explicit.tools_root.as_deref(), Some("cli-root"));
        assert_eq!(explicit.auth_token_env.as_deref(), Some("CLI_TOKEN"));
        assert_eq!(explicit.session_store.as_deref(), Some("cli-store"));
        assert_eq!(explicit.execution, ExecutionMode::Local);
    }

    #[test]
    fn real_tools_default_to_development_and_strict_is_explicit() {
        assert!(matches!(
            parse_args(&argv(&["--tools", "real"])),
            CliAction::Run {
                tools: Some(nxa_config::ServerToolsMode::Real),
                strict_tools: false,
                ..
            }
        ));
        assert!(matches!(
            parse_args(&argv(&["--tools", "real", "--strict-tools"])),
            CliAction::Run {
                tools: Some(nxa_config::ServerToolsMode::Real),
                strict_tools: true,
                ..
            }
        ));
    }

    #[test]
    fn container_mode_requires_real_tools_and_digest_images_and_defaults_workspace() {
        let args = [
            "--tools",
            "real",
            "--execution",
            "container",
            "--gateway-image",
            "gateway@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "--container-image",
            "worker@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        ];
        assert!(matches!(
            parse_args(&argv(&args)),
            CliAction::Run {
                execution: Some(ExecutionMode::Container),
                tools: Some(nxa_config::ServerToolsMode::Real),
                tools_root: None,
                ..
            }
        ));
        assert!(matches!(
            parse_args(&argv(&["--execution", "container"])),
            CliAction::Run { .. }
        ));
        assert!(!valid_startup_selection(
            ExecutionMode::Container,
            false,
            false,
            None,
            None,
            None,
            false,
        ));
        #[cfg(feature = "container")]
        assert!(nxa_container::validate_image_reference("gateway:latest").is_err());
        assert!(!valid_startup_selection(
            ExecutionMode::Container,
            true,
            true,
            None,
            Some("gateway@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            Some("worker@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
            false,
        ));
    }

    #[test]
    fn benchmark_pilot_is_explicit_and_requires_container_tools() {
        assert!(matches!(
            parse_args(&argv(&["--benchmark-pilot"])),
            CliAction::Run { .. }
        ));
        assert!(!valid_startup_selection(
            ExecutionMode::Local,
            false,
            false,
            None,
            None,
            None,
            true,
        ));
        assert!(!valid_startup_selection(
            ExecutionMode::Local,
            true,
            false,
            None,
            None,
            None,
            true,
        ));
        let args = [
            "--tools",
            "real",
            "--execution",
            "container",
            "--gateway-image",
            "gateway@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "--container-image",
            "worker@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "--benchmark-pilot",
        ];
        assert!(matches!(
            parse_args(&argv(&args)),
            CliAction::Run {
                benchmark_pilot: true,
                execution: Some(ExecutionMode::Container),
                ..
            }
        ));
        assert!(valid_startup_selection(
            ExecutionMode::Container,
            true,
            false,
            None,
            Some("gateway@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            Some("worker@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
            true,
        ));
        usage(&["--benchmark-pilot", "--benchmark-pilot"]);
    }

    #[test]
    fn benchmark_pilot_budget_is_large_but_finite_and_validated() {
        let mut limits = Limits::m0_test();
        limits.max_model_turns_per_run = BENCHMARK_MAX_MODEL_TURNS;
        limits.max_tool_calls_per_run = BENCHMARK_MAX_TOOL_CALLS;
        limits.max_tool_calls_per_turn = BENCHMARK_MAX_TOOL_CALLS_PER_TURN;
        limits.run_duration = Limits::M0_TEST_MAX_DURATION;
        limits.per_tool_timeout = super::BENCHMARK_TOOL_TIMEOUT;
        limits.retained_context_items = BENCHMARK_RETAINED_CONTEXT_ITEMS;
        assert_eq!(limits.max_model_turns_per_run, 500);
        assert_eq!(limits.max_tool_calls_per_run, 4_096);
        assert_eq!(
            limits.per_tool_timeout,
            std::time::Duration::from_secs(3_600)
        );
        assert_eq!(
            limits.run_duration,
            std::time::Duration::from_secs(24 * 60 * 60)
        );
        assert!(limits.validate().is_ok());
    }

    #[test]
    fn ordinary_server_uses_benchmark_runtime_limits() {
        let limits = super::server_runtime_limits();
        assert_eq!(
            limits.per_tool_timeout,
            std::time::Duration::from_secs(3_600)
        );
        assert_eq!(limits.run_duration, std::time::Duration::from_secs(86_400));
        assert!(limits.validate().is_ok());
    }

    #[test]
    fn auth_token_source_is_an_environment_variable_name_only() {
        assert!(matches!(
            parse_args(&argv(&["--auth-token-env", "NXA_SERVER_TOKEN"])),
            CliAction::Run {
                auth_token_env: Some(name),
                ..
            } if name == "NXA_SERVER_TOKEN"
        ));
        usage(&["--auth-token-env"]);
        usage(&["--auth-token-env", ""]);
    }

    #[test]
    fn session_store_is_explicit_and_preserves_the_directory() {
        assert!(matches!(
            parse_args(&argv(&[])),
            CliAction::Run {
                session_store: None,
                ..
            }
        ));
        assert!(matches!(
            parse_args(&argv(&["--session-store", "run/private session-store", "--port", "9401"])),
            CliAction::Run { session_store: Some(directory), port: Some(9401), .. }
                if directory == "run/private session-store"
        ));
        usage(&["--session-store"]);
        usage(&["--session-store", ""]);
        usage(&["--session-store", "--port", "9401"]);
        usage(&["--session-store", "first", "--session-store", "second"]);
    }

    /// `--port N` is the only way to move the listener off the default, so a
    /// valid value must be reported unchanged.
    #[test]
    fn port_flag_selects_the_requested_port() {
        assert_eq!(port(&["--port", "9401"]), 9401);
    }

    /// The value is parsed as a plain decimal `u16`: both ends of the range
    /// are accepted by the parser, and leading zeros are not read as an
    /// octal literal. Port 0 is a bind failure that belongs to `main`, not a
    /// rejection here.
    #[test]
    fn port_flag_accepts_the_whole_u16_range_in_decimal() {
        assert_eq!(port(&["--port", "0"]), 0);
        assert_eq!(port(&["--port", "65535"]), u16::MAX);
        assert_eq!(port(&["--port", "00080"]), 80);
    }

    /// Passing the default explicitly must be indistinguishable from omitting
    /// the flag, which keeps the two spellings of the same configuration
    /// equivalent.
    #[test]
    fn explicit_default_port_matches_the_omitted_flag() {
        assert_eq!(port(&["--port", "8471"]), DEFAULT_PORT);
    }

    /// Repeating the flag is accepted by the loop and the last occurrence
    /// wins, matching how `main` treats the result as the final value rather
    /// than as a list.
    #[test]
    fn repeated_port_flag_takes_the_last_value() {
        assert_eq!(port(&["--port", "9401", "--port", "9402"]), 9402);
    }

    /// Every rejection path reports usage instead of guessing: unknown
    /// flags, a flag with no value, an unparsable port, and both help
    /// spellings. `main` turns each into the usage banner plus exit 2.
    #[test]
    fn rejection_paths_report_usage() {
        usage(&["--bogus"]);
        usage(&["--port"]);
        usage(&["--port", "not-a-port"]);
        usage(&["--port", "-1"]);
        usage(&["--config"]);
        usage(&["--help"]);
        usage(&["-h"]);
    }

    /// `--config PATH` is the only way to name a file explicitly, so a
    /// supplied value must be reported verbatim and the port must be
    /// unaffected: the two flags are independent, not positional.
    #[test]
    fn config_flag_selects_the_requested_path() {
        assert_eq!(
            config(&["--config", "/tmp/nxa-config.json"]),
            Some("/tmp/nxa-config.json".to_owned())
        );
        assert_eq!(port(&["--config", "/tmp/nxa-config.json"]), DEFAULT_PORT);
    }

    /// The parser never substitutes a default path: `None` means "no
    /// explicit path", and `resolve_path` then applies the `NXA_CONFIG`
    /// environment variable and the platform default. Parsing the value
    /// here would duplicate that precedence and let the two disagree.
    #[test]
    fn no_config_flag_leaves_path_resolution_to_the_config_layer() {
        assert_eq!(config(&[]), None);
        assert_eq!(config(&["--port", "9401"]), None);
    }

    /// Repeating the flag follows the same last-occurrence rule as
    /// `--port`, so a wrapper script can append an override.
    #[test]
    fn repeated_config_flag_takes_the_last_value() {
        assert_eq!(
            config(&[
                "--config",
                "/tmp/first.json",
                "--config",
                "/tmp/second.json"
            ]),
            Some("/tmp/second.json".to_owned())
        );
    }

    /// An empty value is preserved rather than dropped, so the resolver
    /// sees exactly what the user passed and applies its own documented
    /// empty-path rule instead of this layer inventing a default.
    #[test]
    fn empty_config_value_is_preserved_for_the_resolver() {
        assert_eq!(config(&["--config", ""]), Some(String::new()));
    }

    /// Both flags may be combined in either order; neither consumes the
    /// other's value, so the two spellings must be equivalent. Tool flags
    /// default to scripted fakes with no root.
    #[test]
    fn port_and_config_flags_combine_independently() {
        assert_eq!(
            run(&["--port", "9401", "--config", "/tmp/c.json"]),
            (Some(9401), Some("/tmp/c.json".to_owned()), None, None)
        );
        assert_eq!(
            run(&["--config", "/tmp/c.json", "--port", "9401"]),
            (Some(9401), Some("/tmp/c.json".to_owned()), None, None)
        );
    }

    /// `--tools` selects the executor with no root by default; `fake` is
    /// explicit and equivalent to omitting the flag.
    #[test]
    fn tools_flag_selects_fake_by_default_and_real_on_request() {
        assert_eq!(tools(&[]), (false, None));
        assert_eq!(tools(&["--tools", "fake"]), (false, None));
        assert_eq!(tools(&["--tools", "real"]), (true, None));
    }

    /// `--tools-root` names the jail explicitly and combines with `--tools
    /// real`; anything else is usage, never a silent default.
    #[test]
    fn tools_root_names_the_jail_explicitly() {
        assert_eq!(
            tools(&["--tools", "real", "--tools-root", "/srv/root"]),
            (true, Some("/srv/root".to_owned()))
        );
        assert_eq!(
            tools(&["--tools-root", "/srv/root", "--tools", "real"]),
            (true, Some("/srv/root".to_owned()))
        );
    }

    /// Unknown tool names and a missing root value are usage errors: the
    /// server must not guess an executor.
    #[test]
    fn unknown_tools_or_missing_roots_are_usage() {
        usage(&["--tools"]);
        usage(&["--tools", "shell"]);
        usage(&["--tools", ""]);
        usage(&["--tools-root"]);
    }
}
