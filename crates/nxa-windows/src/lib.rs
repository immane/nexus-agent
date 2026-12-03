//! Native Windows platform primitives. The AppContainer command sandbox
//! remains a test-only experiment.

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub mod app_data;

#[cfg(any(
    test,
    all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")
))]
mod path;

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub mod ntfs;
