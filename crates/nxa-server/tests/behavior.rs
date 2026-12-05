//! Behavioral integration tests share one executable to avoid repeated linking.

mod api_flows;
mod auth_flows;
mod http_parser;
mod json_encoding;
#[cfg(unix)]
mod project_flows;
mod provider_sessions;
#[cfg(unix)]
mod server_config;
#[cfg(unix)]
mod session_store;
mod startup_exits;
mod support;
#[cfg(unix)]
mod tools_real;
mod web_flow;
mod web_shell;
#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
mod windows_native;
#[cfg(unix)]
mod writable_helpers;
