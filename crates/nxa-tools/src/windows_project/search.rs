//! Bounded literal project search using the same handle-bound read checks
//! as `host_read`; PowerShell and ambient filesystem reads are not involved.

use std::io::{Read, Seek, SeekFrom};

use nxa_core::{SEARCH_SCAN_ENTRY_LIMIT, SEARCH_TOTAL_READ_BYTES};

use crate::contract::{SEARCH_READ_BUDGET_STOP, SEARCH_SCAN_BUDGET_STOP};

use super::*;

pub fn windows_workspace_search_tool(
    root: &Path,
    settings: &ToolsSettings,
) -> Result<ToolRegistration, AgentError> {
    windows_workspace_search_tool_with_budgets(
        root,
        settings,
        SEARCH_SCAN_ENTRY_LIMIT,
        SEARCH_TOTAL_READ_BYTES,
    )
}

/// Search with explicit search-wide budgets. Production passes the shared
/// constants; tests use smaller values to exercise both stops.
#[doc(hidden)]
pub fn windows_workspace_search_tool_with_budgets(
    root: &Path,
    settings: &ToolsSettings,
    scan_entries: usize,
    total_read_bytes: u64,
) -> Result<ToolRegistration, AgentError> {
    settings
        .validate()
        .map_err(|_| error(ErrorCategory::InvalidInput, "tools settings are invalid"))?;
    let spec = ToolSpec::new(
        ToolId::new("host_search", M0_REVISION).expect("static tool identity"),
        "Search UTF-8 text recursively for a case-sensitive literal. Use a project-relative directory or . for the root. Returns search-relative paths and line numbers. Protected paths, reparse points and hard-linked files are unavailable. A truncated result is not exhaustive.",
        SEARCH_SCHEMA,
    )?;
    Ok(ToolRegistration::read(Arc::new(ProjectSearch {
        roots: bind_roots(root, &profile()?, true)?,
        scan_entries,
        total_read_bytes,
        file_bytes: settings.search_file_bytes as usize,
        spec,
    })))
}

struct ProjectSearch {
    roots: Roots,
    scan_entries: usize,
    total_read_bytes: u64,
    file_bytes: usize,
    spec: ToolSpec,
}

impl ToolPort for ProjectSearch {
    fn describe(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        match self.run(call, context, self.scan_entries, self.total_read_bytes) {
            Ok((content, truncated)) => ToolOutcome::from_bounded_content(
                ExecutionStatus::Succeeded,
                EffectState::KnownNotApplied,
                Evidence::HostObserved,
                content,
                truncated,
            )
            .unwrap_or_else(|_| failure(ErrorCategory::ToolFailure)),
            Err(error) => failure(error.category()),
        }
    }
}

impl ProjectSearch {
    fn run(
        &self,
        call: &ToolCall,
        context: &ToolContext,
        scan_entries: usize,
        total_read_bytes: u64,
    ) -> Result<(String, bool), AgentError> {
        let args: serde_json::Value =
            serde_json::from_str(call.args().as_str()).map_err(|_| invalid_arguments())?;
        let args = args
            .as_object()
            .filter(|args| args.len() == 2)
            .ok_or_else(invalid_arguments)?;
        let get = |key| {
            args.get(key)
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty())
                .ok_or_else(invalid_arguments)
        };
        let raw = get("path")?;
        let path = Path::new(if raw == "." { "" } else { raw });
        let query = get("query")?;
        context.check_active()?;
        let project = self.roots.project.bind()?;
        let home = self.roots.home.bind()?;
        let protection = Protection::capture(&project, &home, context)?;
        if protection.blocks_path(path) {
            return Err(denied());
        }
        let base_handle = project.open_directory(path).map_err(file_error)?;
        let base = base_handle.actual_path().map_err(file_error)?;
        if protection.blocks(&base, base_handle.identity()) {
            return Err(denied());
        }
        let mut pending = vec![base.clone()];
        let mut remaining = scan_entries;
        let mut read_bytes = total_read_bytes;
        let mut output = String::new();
        let mut truncated = false;
        let mut stop = None;
        'search: while let Some(path) = pending.pop() {
            context.check_active()?;
            if remaining == 0 {
                stop = Some(SEARCH_SCAN_BUDGET_STOP);
                break;
            }
            if read_bytes == 0 {
                stop = Some(SEARCH_READ_BUDGET_STOP);
                break;
            }
            let mut directory = project.open_directory(&path).map_err(file_error)?;
            let mut listing = directory.list(remaining).map_err(file_error)?;
            let protection = Protection::capture(&project, &home, context)?;
            if directory.actual_path().map_err(file_error)? != path
                || protection.blocks(&path, directory.identity())
            {
                return Err(denied());
            }
            let scan_exhausted = listing.truncated;
            truncated |= scan_exhausted;
            remaining -= listing.scanned;
            listing.entries.sort_unstable_by(|a, b| a.name.cmp(&b.name));
            for entry in listing.entries {
                context.check_active()?;
                if !entry
                    .name
                    .to_str()
                    .is_some_and(|name| !name.chars().any(char::is_control))
                {
                    continue;
                }
                let entry_path = path.join(&entry.name);
                if protection.blocks_path(&entry_path) {
                    continue;
                }
                if entry.is_dir {
                    pending.push(entry_path);
                    continue;
                }
                if read_bytes == 0 {
                    stop = Some(SEARCH_READ_BUDGET_STOP);
                    break 'search;
                }
                let limit = (self.file_bytes as u64 + 1).min(read_bytes);
                let result = read_verified(
                    &project,
                    &home,
                    &entry_path,
                    &protection,
                    context,
                    |file, actual| {
                        if actual != entry_path {
                            return Err(denied());
                        }
                        let file_size = file.seek(SeekFrom::End(0)).map_err(file_error)?;
                        file.seek(SeekFrom::Start(0)).map_err(file_error)?;
                        let mut bytes = Vec::new();
                        let mut chunk = [0u8; 8192];
                        while (bytes.len() as u64) < limit {
                            context.check_active()?;
                            let length = chunk.len().min(
                                usize::try_from(limit - bytes.len() as u64).unwrap_or(usize::MAX),
                            );
                            let count = file.read(&mut chunk[..length]).map_err(file_error)?;
                            if count == 0 {
                                break;
                            }
                            read_bytes -= count as u64;
                            bytes.extend_from_slice(&chunk[..count]);
                        }
                        Ok((bytes, file_size))
                    },
                );
                context.check_active()?;
                let Ok((mut bytes, file_size)) = result else {
                    continue;
                };
                let partial = bytes.len() as u64 == limit;
                let stopped_by_total =
                    read_bytes == 0 && limit < self.file_bytes as u64 + 1 && file_size > limit;
                truncated |= partial;
                bytes.truncate(self.file_bytes);
                // A byte-limited cut can end inside a UTF-8 code point.
                let text = match std::str::from_utf8(&bytes) {
                    Ok(text) => text,
                    Err(error) if partial && error.error_len().is_none() => {
                        std::str::from_utf8(&bytes[..error.valid_up_to()]).expect("valid prefix")
                    }
                    Err(_) => {
                        if stopped_by_total {
                            stop = Some(SEARCH_READ_BUDGET_STOP);
                            break 'search;
                        }
                        continue;
                    }
                };
                if text.contains('\0') {
                    if stopped_by_total {
                        stop = Some(SEARCH_READ_BUDGET_STOP);
                        break 'search;
                    }
                    continue;
                }
                let relative = entry_path.strip_prefix(&base).map_err(|_| denied())?;
                let relative = relative.to_str().ok_or_else(denied)?.replace('\\', "/");
                for (index, line) in text.lines().enumerate() {
                    context.check_active()?;
                    if !line.contains(query) {
                        continue;
                    }
                    let prefix = format!("{relative}:{}:", index + 1);
                    if output.len() + prefix.len() + line.len() + 1 > context.output_budget_bytes()
                    {
                        return Ok((output, true));
                    }
                    output.push_str(&prefix);
                    output.push_str(line);
                    output.push('\n');
                }
                if stopped_by_total {
                    stop = Some(SEARCH_READ_BUDGET_STOP);
                    break 'search;
                }
            }
            if scan_exhausted {
                stop = Some(SEARCH_SCAN_BUDGET_STOP);
                break;
            }
        }
        if let Some(marker) = stop {
            output.push_str(marker);
            truncated = true;
        }
        Ok((output, truncated))
    }
}
