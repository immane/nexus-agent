//! Bounded literal project search using the same handle-bound read checks
//! as `host_read`; PowerShell and ambient filesystem reads are not involved.

use std::io::Read;

use super::*;

const SEARCH_SCHEMA: &str = r#"{"type":"object","properties":{"path":{"type":"string"},"query":{"type":"string"}},"required":["path","query"],"additionalProperties":false}"#;
const TOTAL_READ_BYTES: usize = 32 * 1024 * 1024;

pub fn windows_workspace_search_tool(
    root: &Path,
    settings: &ToolsSettings,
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
        scan_limit: settings.list_entry_limit.min(MAX_DIRECTORY_SCAN_ENTRIES),
        file_bytes: settings.search_file_bytes as usize,
        spec,
    })))
}

struct ProjectSearch {
    roots: Roots,
    scan_limit: usize,
    file_bytes: usize,
    spec: ToolSpec,
}

impl ToolPort for ProjectSearch {
    fn describe(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        match self.run(call, context) {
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
    fn run(&self, call: &ToolCall, context: &ToolContext) -> Result<(String, bool), AgentError> {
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
        let mut remaining = self.scan_limit;
        let mut read_bytes = TOTAL_READ_BYTES;
        let mut output = String::new();
        let mut truncated = false;
        while let Some(path) = pending.pop() {
            context.check_active()?;
            if remaining == 0 || read_bytes == 0 {
                return Ok((output, true));
            }
            let mut directory = project.open_directory(&path).map_err(file_error)?;
            let mut listing = directory.list(remaining).map_err(file_error)?;
            let protection = Protection::capture(&project, &home, context)?;
            if directory.actual_path().map_err(file_error)? != path
                || protection.blocks(&path, directory.identity())
            {
                return Err(denied());
            }
            truncated |= listing.truncated;
            remaining = if listing.truncated {
                0
            } else {
                remaining - listing.entries.len()
            };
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
                    return Ok((output, true));
                }
                let limit = (self.file_bytes + 1).min(read_bytes);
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
                        let mut bytes = Vec::new();
                        let mut chunk = [0u8; 8192];
                        while bytes.len() < limit {
                            context.check_active()?;
                            let length = chunk.len().min(limit - bytes.len());
                            let count = file.read(&mut chunk[..length]).map_err(file_error)?;
                            if count == 0 {
                                break;
                            }
                            read_bytes -= count;
                            bytes.extend_from_slice(&chunk[..count]);
                        }
                        Ok(bytes)
                    },
                );
                context.check_active()?;
                let Ok(mut bytes) = result else { continue };
                let partial = bytes.len() == limit;
                truncated |= partial;
                bytes.truncate(self.file_bytes);
                // A byte-limited cut can end inside a UTF-8 code point.
                let text = match std::str::from_utf8(&bytes) {
                    Ok(text) => text,
                    Err(error) if partial && error.error_len().is_none() => {
                        std::str::from_utf8(&bytes[..error.valid_up_to()]).expect("valid prefix")
                    }
                    Err(_) => continue,
                };
                if text.contains('\0') {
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
            }
        }
        Ok((output, truncated))
    }
}
