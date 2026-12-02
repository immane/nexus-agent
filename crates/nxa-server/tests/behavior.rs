//! Behavioral integration tests share one executable to avoid repeated linking.

mod api_flows;
mod auth_flows;
mod http_parser;
mod json_encoding;
mod project_flows;
mod provider_sessions;
mod server_config;
mod session_store;
mod support;
mod tools_real;
mod web_flow;
mod web_shell;
mod writable_helpers;
