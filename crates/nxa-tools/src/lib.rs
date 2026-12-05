//! `nxa-tools`: real tool executors behind narrow filesystem jails.
//!
//! This crate owns the real [`nxa_core::ToolPort`] implementations. On Unix:
//! `ScopedReader` (`host_read`), `ScopedLister` (`host_list`),
//! `ScopedSearcher` (`host_search`), `ScopedWriter` (`host_write`),
//! `ScopedPatcher` (`host_patch`), and `SandboxedExecutor` (`host_exec`,
//! OS-sandboxed argv), all at the M0 revision. Strict adapters use one jail;
//! `strict_tools` and `development_tools` provide the shared host
//! compositions used by frontends. `development_file_tools` accepts exact
//! canonical runtime scopes for external paths too. Runtime policy decides
//! approvals, not the adapters.
//! `host_exec` runs only behind an available mandatory
//! platform sandbox and never falls back to an unsandboxed process.
//! On Windows x64 MSVC, `project_read_tools` exposes project-local reads
//! and listings. The Beta frontend also composes native search and
//! create-only writes with sandboxed MXC PowerShell.
//!
//! # Unix jail model
//!
//! - The root is canonicalized and bound to a directory descriptor at
//!   construction (symlinks in the root itself are resolved there).
//! - Calls resolve policy paths first, then walk the resulting relative path
//!   from the bound descriptor without following changed symlink components.
//!   Swapped components fail closed rather than redirecting access outside
//!   the root.
//! - Only regular files are read. Missing files, directories, special
//!   files, and non-UTF-8 content fail with `Failed`/`Unknown`/`Uncertain`
//!   and a static diagnostic that never echoes the path.
//! - Content is cut to the effective output budget on a UTF-8 boundary
//!   with the truncation flag set, exactly like bounded fake output.
//! - Reads are chunked and observe live cancellation between chunks.
//!
//! # Residual risks (documented, not hidden)
//!
//! Descriptor-relative access binds each opened object, but external writers
//! can still race the final compare-and-rename window. Updates are staged in
//! the destination directory and are atomically visible on rename; no
//! crash-durability guarantee is made. Replacements preserve supported
//! metadata and fail closed when required metadata cannot be retained.
//!
//! # Dependency justification
//!
//! `nxa-core` supplies the port, outcome, and budget types. `serde_json`
//! only decodes the already-validated argument object; schema validation
//! stays at registration. `nxa-permissions` shares canonical directory and
//! protected-path rules with runtime policy without a runtime/tools dependency.
//! `nxa-config` supplies validated operational ceilings for listing and search.

#![forbid(unsafe_code)]

mod contract;

#[cfg(unix)]
mod development;
#[cfg(unix)]
mod exec;
#[cfg(unix)]
mod fs_access;
#[cfg(unix)]
mod ownership;
#[cfg(unix)]
mod project_image;
#[cfg(unix)]
pub mod skills;
#[cfg(unix)]
pub use development::{
    LOCAL_TOOL_COUNT, development_file_tools, development_file_tools_with_settings,
    development_tools, development_tools_with_ownership, development_tools_with_settings,
    project_read_tools, strict_tools, strict_tools_with_settings,
};
#[cfg(unix)]
pub mod fs;

#[cfg(unix)]
pub use exec::SandboxedExecutor;
#[cfg(unix)]
pub use fs::{ScopedLister, ScopedPatcher, ScopedReader, ScopedSearcher, ScopedWriter};
#[cfg(unix)]
pub use ownership::{EditProject, MutationOwnership};
#[cfg(unix)]
pub use project_image::ProjectImageReader;
#[cfg(unix)]
pub mod plugins;

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
mod windows_project;
#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
mod windows_read;
#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub use windows_project::{ProjectImageReader, project_read_tools, windows_workspace_read_tools};
#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-exec-beta"
))]
pub use windows_project::{
    windows_workspace_create_tool, windows_workspace_search_tool,
    windows_workspace_search_tool_with_budgets,
};

#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "windows-exec-internal"
))]
#[doc(hidden)]
pub mod windows_exec;

#[cfg(all(
    feature = "windows-exec-beta",
    any(
        test,
        all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")
    )
))]
mod windows_beta_args;

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub mod fs {
    pub use crate::windows_read::{
        HOST_LIST_TOOL, HOST_READ_TOOL, LIST_SCHEMA, READ_SCHEMA, SEARCH_SCHEMA,
        valid_read_arguments,
    };
}
