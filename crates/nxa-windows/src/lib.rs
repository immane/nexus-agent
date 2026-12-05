//! Native Windows platform primitives. Command execution is not registered.

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub mod app_data;

#[cfg(any(
    test,
    all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")
))]
mod path;

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub mod ntfs;

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub mod random;

#[cfg(any(
    test,
    all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")
))]
pub mod mxc;
