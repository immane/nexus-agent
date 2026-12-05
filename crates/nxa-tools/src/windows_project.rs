//! Windows project-local read ports. Frontend composition and command
//! isolation are separate from this registration boundary.

mod preview;
pub use preview::ProjectImageReader;

#[cfg(feature = "windows-exec-beta")]
mod write;
#[cfg(feature = "windows-exec-beta")]
pub use write::windows_workspace_create_tool;
#[cfg(feature = "windows-exec-beta")]
mod search;
#[cfg(feature = "windows-exec-beta")]
pub use search::windows_workspace_search_tool;

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nxa_config::ToolsSettings;
use nxa_core::{
    AgentError, EffectState, ErrorCategory, Evidence, ExecutionStatus, M0_REVISION, RetryGuidance,
    ToolCall, ToolContext, ToolId, ToolOutcome, ToolPort, ToolRegistration, ToolSpec,
};
use nxa_permissions::{HOME_CREDENTIAL_PATHS, ROOT_ENV_PATHS};
use nxa_windows::ntfs::{BoundRoot, FileIdentity, MAX_DIRECTORY_SCAN_ENTRIES, OpenedFile};

use crate::windows_read::{
    HOST_LIST_TOOL, HOST_READ_TOOL, LIST_SCHEMA, READ_SCHEMA, SEARCH_SCHEMA, read_page,
    read_text_page,
};

/// Registers only project-local `host_read` and `host_list` on Windows.
/// Both the project and `USERPROFILE` must be absolute fixed NTFS paths.
pub fn project_read_tools(
    root: &Path,
    settings: &ToolsSettings,
) -> Result<Vec<ToolRegistration>, AgentError> {
    project_tools(root, settings, false)
}

/// Windows frontend composition additionally refuses broad roots and overlap
/// with host-owned application data, without opening or creating that store.
pub fn windows_workspace_read_tools(
    root: &Path,
    settings: &ToolsSettings,
) -> Result<Vec<ToolRegistration>, AgentError> {
    project_tools(root, settings, true)
}

fn project_tools(
    root: &Path,
    settings: &ToolsSettings,
    workspace: bool,
) -> Result<Vec<ToolRegistration>, AgentError> {
    let home = profile()?;
    build(root, &home, settings, workspace)
}

fn profile() -> Result<PathBuf, AgentError> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .ok_or_else(|| {
            error(
                ErrorCategory::InvalidInput,
                "Windows profile is unavailable",
            )
        })
}

fn build(
    root: &Path,
    home: &Path,
    settings: &ToolsSettings,
    workspace: bool,
) -> Result<Vec<ToolRegistration>, AgentError> {
    settings
        .validate()
        .map_err(|_| error(ErrorCategory::InvalidInput, "tools settings are invalid"))?;
    let roots = bind_roots(root, home, workspace)?;
    let roots = Arc::new(roots);
    [Operation::Read, Operation::List]
        .into_iter()
        .map(|operation| {
            let (name, description, schema) = match operation {
                Operation::Read => (
                    HOST_READ_TOOL,
                    "Read a bounded UTF-8 byte page from a project-relative file. Defaults: offset=0, limit=8192; both must be integers, limit is 4..16384. Follow next_offset on truncation. Protected paths, reparse points and hard-linked files are unavailable.",
                    READ_SCHEMA,
                ),
                Operation::List => (
                    HOST_LIST_TOOL,
                    "List bounded direct children of a project-relative directory. Use . for the project root. Protected paths and reparse points are omitted.",
                    LIST_SCHEMA,
                ),
            };
            let id = ToolId::new(name, M0_REVISION).expect("static tool identity");
            let spec = ToolSpec::new(id, description, schema)?;
            Ok(ToolRegistration::read(Arc::new(ProjectRead {
                roots: Arc::clone(&roots),
                operation,
                scan_limit: settings.list_entry_limit.min(MAX_DIRECTORY_SCAN_ENTRIES),
                spec,
            })))
        })
        .collect()
}

fn bind_roots(root: &Path, home: &Path, workspace: bool) -> Result<Roots, AgentError> {
    let roots = Roots {
        project: Root::new(root, "Windows project root is invalid")?,
        home: Root::new(home, "Windows profile is invalid")?,
    };
    if workspace {
        if starts_with(&roots.home.location, &roots.project.location) {
            return Err(error(
                ErrorCategory::PermissionDenied,
                "Windows project contains or is the user profile root",
            ));
        }
        let project = roots.project.bind().map_err(|_| {
            error(
                ErrorCategory::PermissionDenied,
                "Windows project root identity could not be reverified",
            )
        })?;
        let overlaps =
            nxa_windows::app_data::project_overlaps_private_data(&project).map_err(|_| {
                error(
                    ErrorCategory::PermissionDenied,
                    "Windows Local AppData overlap could not be checked",
                )
            })?;
        if overlaps {
            return Err(error(
                ErrorCategory::PermissionDenied,
                "Windows project overlaps private application data",
            ));
        }
    }
    Ok(roots)
}

struct Root {
    configured: PathBuf,
    location: PathBuf,
    identity: FileIdentity,
}

impl Root {
    fn new(path: &Path, message: &'static str) -> Result<Self, AgentError> {
        let bound =
            BoundRoot::open(path).map_err(|_| error(ErrorCategory::InvalidInput, message))?;
        Ok(Self {
            configured: path.to_owned(),
            location: bound
                .actual_path()
                .map_err(|_| error(ErrorCategory::InvalidInput, message))?,
            identity: bound.identity(),
        })
    }

    fn bind(&self) -> Result<BoundRoot, AgentError> {
        let bound = BoundRoot::open(&self.configured).map_err(|_| denied())?;
        if bound.identity() != self.identity
            || bound.actual_path().map_err(|_| denied())? != self.location
        {
            return Err(denied());
        }
        Ok(bound)
    }
}

struct Roots {
    project: Root,
    home: Root,
}

struct Protection {
    // Both roots have handle-derived volume-GUID paths, so drive aliases
    // cannot make a project inside the profile look like a different tree.
    project: PathBuf,
    denied_paths: Vec<PathBuf>,
    denied_objects: HashSet<FileIdentity>,
}

impl Protection {
    fn capture(
        project: &BoundRoot,
        home: &BoundRoot,
        context: &ToolContext,
    ) -> Result<Self, AgentError> {
        let project_path = project.actual_path().map_err(|_| denied())?;
        let home_path = home.actual_path().map_err(|_| denied())?;
        let mut protection = Self {
            project: project_path,
            denied_paths: Vec::new(),
            denied_objects: HashSet::new(),
        };
        for (root, base, paths) in [
            (project, protection.project.clone(), ROOT_ENV_PATHS),
            (home, home_path.clone(), ROOT_ENV_PATHS),
            (home, home_path, HOME_CREDENTIAL_PATHS),
        ] {
            for name in paths {
                context.check_active()?;
                let path = Path::new(name);
                protection.denied_paths.push(base.join(path));
                // Do not resolve a reparse point to guess which object it
                // protects. Uninspectable known paths fail closed.
                if let Some((id, actual)) = root.inspect_entry(path).map_err(|_| denied())? {
                    protection.denied_paths.push(base.join(actual));
                    protection.denied_objects.insert(id);
                }
            }
        }
        if protection.blocks(Path::new(""), project.identity()) {
            return Err(denied());
        }
        Ok(protection)
    }

    fn blocks(&self, relative: &Path, id: FileIdentity) -> bool {
        self.denied_objects.contains(&id) || self.blocks_path(relative)
    }

    fn blocks_path(&self, relative: &Path) -> bool {
        let path = self.project.join(relative);
        self.denied_paths
            .iter()
            .any(|blocked| starts_with(&path, blocked))
    }
}

fn starts_with(path: &Path, base: &Path) -> bool {
    let mut path = path.components();
    base.components().all(|component| {
        path.next()
            .is_some_and(|part| part.as_os_str().eq_ignore_ascii_case(component.as_os_str()))
    })
}

#[derive(Clone, Copy)]
enum Operation {
    Read,
    List,
}

struct ProjectRead {
    roots: Arc<Roots>,
    operation: Operation,
    scan_limit: usize,
    spec: ToolSpec,
}

impl ToolPort for ProjectRead {
    fn describe(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        let outcome = match self.run(call, context) {
            Ok((content, truncated)) => ToolOutcome::from_bounded_content(
                ExecutionStatus::Succeeded,
                EffectState::KnownNotApplied,
                Evidence::HostObserved,
                content,
                truncated,
            )
            .unwrap_or_else(|_| failure(ErrorCategory::ToolFailure)),
            Err(error) => failure(error.category()),
        };
        outcome
            .enforce_budget(context.output_budget_bytes())
            .expect("valid read output budget")
    }
}

impl ProjectRead {
    fn run(&self, call: &ToolCall, context: &ToolContext) -> Result<(String, bool), AgentError> {
        context.check_active()?;
        let args: serde_json::Value =
            serde_json::from_str(call.args().as_str()).map_err(|_| invalid_arguments())?;
        let raw = args
            .get("path")
            .and_then(serde_json::Value::as_str)
            .filter(|path| !path.is_empty())
            .ok_or_else(invalid_arguments)?;
        let page = match self.operation {
            Operation::Read => Some(read_page(&args).ok_or_else(invalid_arguments)?),
            Operation::List if args.as_object().is_some_and(|object| object.len() == 1) => None,
            Operation::List => return Err(invalid_arguments()),
        };
        let path = if page.is_none() && raw == "." {
            Path::new("")
        } else {
            Path::new(raw)
        };
        let project = self.roots.project.bind()?;
        let home = self.roots.home.bind()?;
        let protection = Protection::capture(&project, &home, context)?;
        if protection.blocks_path(path) {
            return Err(denied());
        }
        let result = match page {
            Some((offset, limit)) => {
                read(&project, &home, path, offset, limit, protection, context)
            }
            None => list(&project, &home, path, self.scan_limit, protection, context),
        }?;
        context.check_active()?;
        Ok(result)
    }
}

fn read(
    project: &BoundRoot,
    home: &BoundRoot,
    path: &Path,
    offset: u64,
    limit: usize,
    protection: Protection,
    context: &ToolContext,
) -> Result<(String, bool), AgentError> {
    read_verified(project, home, path, &protection, context, |file, _| {
        read_text_page(file, offset, limit, context)
    })
}

fn read_verified<T>(
    project: &BoundRoot,
    home: &BoundRoot,
    path: &Path,
    protection: &Protection,
    context: &ToolContext,
    read: impl FnOnce(&mut OpenedFile, &Path) -> Result<T, AgentError>,
) -> Result<T, AgentError> {
    context.check_active()?;
    if protection.blocks_path(path) {
        return Err(denied());
    }
    let mut file = project.open_file(path).map_err(file_error)?;
    let actual = file.actual_path().map_err(file_error)?;
    let stamp = file.stamp().map_err(file_error)?;
    if !stamp.has_single_link() || protection.blocks(&actual, stamp.identity()) {
        return Err(denied());
    }
    let data = read(&mut file, &actual)?;
    let protection = Protection::capture(project, home, context)?;
    if file.actual_path().map_err(file_error)? != actual
        || file.stamp().map_err(file_error)? != stamp
        || protection.blocks(&actual, stamp.identity())
    {
        return Err(denied());
    }
    Ok(data)
}

fn list(
    project: &BoundRoot,
    home: &BoundRoot,
    path: &Path,
    scan_limit: usize,
    protection: Protection,
    context: &ToolContext,
) -> Result<(String, bool), AgentError> {
    let mut directory = project.open_directory(path).map_err(file_error)?;
    let actual = directory.actual_path().map_err(file_error)?;
    let identity = directory.identity();
    if protection.blocks(&actual, identity) {
        return Err(denied());
    }
    let mut listing = directory.list(scan_limit).map_err(file_error)?;
    let protection = Protection::capture(project, home, context)?;
    if directory.actual_path().map_err(file_error)? != actual
        || protection.blocks(&actual, identity)
    {
        return Err(denied());
    }
    listing.entries.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    let mut output = String::new();
    for entry in listing.entries {
        context.check_active()?;
        let Some(name) = entry
            .name
            .to_str()
            .filter(|name| !name.chars().any(char::is_control))
        else {
            continue;
        };
        // An entry from the scan is advisory. Do not disclose an entry
        // whose name or object cannot now be checked through the root.
        let Ok(Some((entry_id, current))) = directory.inspect_entry(&entry.name) else {
            continue;
        };
        if current.file_name() != Some(entry.name.as_os_str())
            || current.parent() != Some(actual.as_path())
            || protection.blocks(&current, entry_id)
        {
            continue;
        }
        let suffix = if entry.is_dir { "/" } else { "" };
        if output.len() + name.len() + suffix.len() + 1 > context.output_budget_bytes() {
            listing.truncated = true;
            break;
        }
        output.push_str(name);
        output.push_str(suffix);
        output.push('\n');
    }
    Ok((output, listing.truncated))
}

fn invalid_arguments() -> AgentError {
    error(ErrorCategory::InvalidInput, "tool arguments are invalid")
}

fn denied() -> AgentError {
    error(
        ErrorCategory::PermissionDenied,
        "project path is unavailable",
    )
}

fn file_error(error: io::Error) -> AgentError {
    match error.kind() {
        io::ErrorKind::InvalidInput
        | io::ErrorKind::PermissionDenied
        | io::ErrorKind::WouldBlock => denied(),
        _ => failure_error(),
    }
}

fn failure_error() -> AgentError {
    error(ErrorCategory::ToolFailure, "project file operation failed")
}

fn error(category: ErrorCategory, message: &'static str) -> AgentError {
    AgentError::new(category, message, RetryGuidance::DoNotRetry).expect("static error")
}

fn failure(category: ErrorCategory) -> ToolOutcome {
    let (status, effect, evidence, message) = match category {
        ErrorCategory::PermissionDenied => (
            ExecutionStatus::Denied,
            EffectState::NotStarted,
            Evidence::HostObserved,
            "project path is unavailable",
        ),
        other => {
            let (status, message) = match other {
                ErrorCategory::Cancelled => (ExecutionStatus::Cancelled, "tool call was cancelled"),
                ErrorCategory::Timeout => (ExecutionStatus::Failed, "tool deadline exceeded"),
                ErrorCategory::ResourceLimit => {
                    (ExecutionStatus::Failed, "read output budget is too small")
                }
                ErrorCategory::InvalidInput => (ExecutionStatus::Failed, "tool input is invalid"),
                _ => (ExecutionStatus::Failed, "project file operation failed"),
            };
            (
                status,
                EffectState::KnownNotApplied,
                Evidence::HostObserved,
                message,
            )
        }
    };
    ToolOutcome::new(status, effect, evidence, message, false).expect("static outcome")
}
