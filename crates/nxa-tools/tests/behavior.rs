//! Behavioral integration tests share one executable to avoid repeated linking.

#[cfg(unix)]
mod exec_sandbox;
#[cfg(unix)]
mod fs_patch;
#[cfg(unix)]
mod fs_read_tools;
#[cfg(unix)]
mod fs_scope;
#[cfg(unix)]
mod fs_write;
#[cfg(target_os = "linux")]
mod linux_replacement_metadata;
mod tool_contract;
#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-exec-internal"
))]
mod windows_exec;
#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-exec-internal"
))]
mod windows_network_exec;
#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
mod windows_project;
#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-exec-internal"
))]
mod windows_runtime_exec;
