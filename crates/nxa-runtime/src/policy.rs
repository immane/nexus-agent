//! Approval policy for the M0 single-run loop.
//!
//! Strict mode permits only scoped reads/listings/searches and the bounded
//! session-local archive reader automatically.
//! Development mode additionally permits project/temp mutations and sandboxed
//! exec, with session directory grants owned by the runtime. Strict automatic
//! execution is fail-closed: [`Policy::authorize`] accepts
//! only a canonical logical project-relative `path` for the exact M0
//! revision, and an invalid policy (wrong revision, or an auto-approved set
//! beyond the scoped read/list/search tools) is rejected by [`Policy::validate`]
//! before it can authorize or scope anything.
//!
//! Admission classification uses the host-registration [`ToolAccess`] carried
//! by the registered tool, never the tool's name alone. In strict mode a
//! mutation, process, or unclassified tool always requires confirmation; in
//! development mode the recognized concrete target still governs project/temp
//! automation. A read-only run denies every non-read category even when a
//! development grant would otherwise allow it. Classification never grants
//! scope; automatic execution still requires a validated resource
//! authorization.
//!
//! Argument text is parsed with the strict workspace validator
//! ([`nxa_validation::parse_object`]), so duplicate keys and depth, node,
//! or byte budget exhaustion are rejected even though [`nxa_core::NormalizedArgs`]
//! itself only checks object-root shape. Ambiguous JSON never reaches a
//! policy decision.
//!
//! Scope and preview text is bounded, control-escaped, and conservatively
//! redacted. An action whose complete redacted preview or resource label
//! exceeds its bound is refused with a static diagnostic: truncated text is
//! never offered for approval, because a hidden suffix could change the
//! target or command and make two distinct operations indistinguishable.
//! A refused action is denied before dispatch (not started), never silently
//! auto-executed. Redaction and marker checks are best-effort only; callers
//! must still pre-redact at the source, and a returned preview is not a
//! secret-free guarantee.
//!
//! Strict mode uses logical paths. Development mode resolves canonical host
//! paths through the shared directory policy; concrete adapters revalidate
//! them. Neither check claims race-free filesystem capabilities.

use nxa_core::approval::MAX_SCOPE_BYTES;
use nxa_core::commands::MAX_SUMMARY_BYTES;
use nxa_core::{
    AgentError, ApprovedScope, ErrorCategory, Limits, M0_REVISION, RetryGuidance, ToolAccess,
    ToolCall, ToolId,
};
use nxa_validation::parse_object;
use nxa_validation::serde_json::{self, Map, Value};

/// The only tool names the M0 policy may automatically authorize. This is the
/// host-owned automatic-authorization allowlist, separate from the
/// registration access category: a [`ToolAccess::Read`] tool is still refused
/// automatic execution unless it is one of these exact built-ins and its
/// arguments resolve to a valid resource scope.
const AUTO_READ_TOOLS: &[&str] = &["host_read", "host_list", "host_search", "host_archive"];

/// Placeholder replacing a redacted JSON value.
const REDACTED_VALUE: &str = "[redacted]";
/// Placeholder replacing a redacted JSON object key.
const REDACTED_KEY: &str = "[redacted-key]";

/// Case-insensitive key substrings treated as secret-bearing. Redaction is
/// deliberately conservative: over-redacting a harmless field is acceptable,
/// under-redacting a credential is not.
const SECRET_KEY_MARKERS: &[&str] = &[
    "password",
    "passwd",
    "secret",
    "token",
    "credential",
    "auth",
    "bearer",
    "cookie",
    "private",
    "apikey",
    "api_key",
    "session",
    "key",
];

/// Best-effort value markers mirroring the core error net. A match rejects
/// the preview instead of displaying it; a non-match does not prove the text
/// is secret-free.
const SECRET_VALUE_MARKERS: &[&str] = &[
    "-----begin",
    "bearer ",
    "sk-",
    "akia",
    "ghp_",
    "xoxb-",
    "password=",
    "passwd=",
    "secret=",
    "api_key=",
    "apikey=",
    "client_secret",
];

/// Policy boundary: which tools need an explicit approval grant.
#[derive(Debug, Clone)]
pub struct Policy {
    auto_tools: Vec<String>,
    revision: u32,
    development: Option<nxa_permissions::DirectoryPolicy>,
    container: bool,
    exploration: bool,
    helper_patch: bool,
    windows_workspace: bool,
}

impl Policy {
    /// M0-test policy: `host_read`/`host_list`/`host_search`/`host_archive`
    /// are automatic, everything else requires confirmation. Revision is
    /// [`M0_REVISION`].
    #[must_use]
    pub fn m0_test() -> Self {
        Self::new(
            AUTO_READ_TOOLS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            M0_REVISION,
        )
    }

    /// Builds a policy with an explicit auto-approved tool-name set.
    ///
    /// Compatibility constructor: it performs no validation. Use
    /// [`Self::try_new`] or call [`Self::validate`] before relying on the
    /// result; [`Self::authorize`] and [`Self::approval_scope`] themselves
    /// fail closed on an invalid policy.
    #[must_use]
    pub fn new(auto_tools: Vec<String>, revision: u32) -> Self {
        Self {
            auto_tools,
            revision,
            development: None,
            container: false,
            exploration: false,
            helper_patch: false,
            windows_workspace: false,
        }
    }

    /// Policy for the trusted, host-composed container adapters. This grants
    /// only the fixed built-in container tool set and binds each call to the
    /// adapter's single `/workspace` scope. Read-only runs are still filtered
    /// by registration access in the runtime dispatch loop.
    #[cfg(feature = "container")]
    #[must_use]
    pub fn container() -> Self {
        Self {
            auto_tools: Vec::new(),
            revision: M0_REVISION,
            development: None,
            container: true,
            exploration: false,
            helper_patch: false,
            windows_workspace: false,
        }
    }

    /// Host-authorized development mode. Existing constructors retain the
    /// strict policy for compatibility and security regression tests.
    pub fn development(root: &std::path::Path) -> Result<Self, AgentError> {
        let mut policy = Self::m0_test();
        policy.development = Some(
            nxa_permissions::DirectoryPolicy::new(root)
                .map_err(|message| policy_error(ErrorCategory::InvalidInput, message))?,
        );
        Ok(policy)
    }

    pub fn is_development(&self) -> bool {
        self.development.is_some()
    }

    /// Authorize the create-only NTFS writer and the MXC PowerShell port
    /// bound to a Windows desktop workspace by the host. Do not use this
    /// policy with other implementations of either tool.
    #[must_use]
    pub fn windows_beta() -> Self {
        let mut policy = Self::m0_test();
        policy.windows_workspace = true;
        policy
    }

    fn authorizes_project_create(&self, access: ToolAccess, tool: &ToolId) -> bool {
        self.windows_workspace
            && access == ToolAccess::Mutation
            && tool.revision() == self.revision
            && tool.name() == "host_write"
    }

    fn authorizes_workspace_command(&self, access: ToolAccess, tool: &ToolId) -> bool {
        self.windows_workspace
            && access == ToolAccess::Process
            && tool.revision() == self.revision
            && tool.name() == "host_exec"
    }

    pub(crate) fn development_root(&self) -> Option<&std::path::Path> {
        self.development
            .as_ref()
            .map(nxa_permissions::DirectoryPolicy::root)
    }

    /// Child-only dispatch to a host-bound file lease. No broker or inherited
    /// directory grant participates in the child authorization.
    pub(crate) fn helper_edit() -> Self {
        let mut policy = Self::m0_test();
        policy.helper_patch = true;
        policy
    }

    fn authorizes_helper_patch(&self, access: ToolAccess, tool: &ToolId) -> bool {
        self.helper_patch
            && access == ToolAccess::Mutation
            && tool.revision() == self.revision
            && tool.name() == "host_patch"
    }

    pub fn is_container(&self) -> bool {
        self.container
    }

    /// Allows the host's two project-local exploration controls without approval.
    #[must_use]
    pub fn with_exploration(mut self) -> Self {
        self.exploration = !self.container;
        self
    }

    fn authorizes_exploration(&self, access: ToolAccess, tool: &ToolId) -> bool {
        self.exploration
            && tool.revision() == self.revision
            && access == ToolAccess::Read
            && matches!(tool.name(), "delegate_start" | "delegate_await")
    }

    /// Whether a host registration revision is allowed by this policy.
    /// Container `host_exec` has a distinct argument contract and therefore
    /// deliberately uses its own revision; all other registrations remain on
    /// the M0 revision.
    pub fn accepts_tool_revision(&self, name: &str, revision: u32) -> bool {
        if self.container && name == "host_exec" {
            revision == M0_REVISION + 2
        } else {
            revision == self.revision
        }
    }

    /// Per-call decision; a tool name alone cannot decide external access.
    ///
    /// `access` is the host registration category carried by the registered
    /// tool. In strict mode a non-read category always requires approval. In
    /// development mode the recognized concrete path target still governs
    /// project/temp automation, while an unclassified or non-process tool
    /// without a recognized target requires approval. Read-only runs deny
    /// every non-read category separately at admission.
    pub fn call_requires_approval(
        &self,
        call: &ToolCall,
        directories: &[std::path::PathBuf],
        access: ToolAccess,
    ) -> Result<bool, AgentError> {
        if self.authorizes_exploration(access, call.tool()) {
            self.validate()?;
            return Ok(false);
        }
        if self.container {
            self.validate_container_call(call, access)?;
            return Ok(false);
        }
        let Some(policy) = &self.development else {
            return Ok(self.requires_approval(access, call.tool()));
        };
        if call.tool().name() == "host_archive" && access == ToolAccess::Read {
            self.authorize(call)?;
            return Ok(false);
        }
        let target = self.development_target(call)?;
        if let Some(path) = target {
            Ok(!policy.is_automatic(&path)
                && !directories
                    .iter()
                    .any(|directory| path.starts_with(directory)))
        } else {
            // Only the concrete sandboxed built-in exec is automatic without
            // an external target. A host category alone does not authorize a
            // custom process tool or establish its resource boundary.
            Ok(access != ToolAccess::Process || call.tool().name() != "host_exec")
        }
    }

    pub fn authorize_with_directories(
        &self,
        call: &ToolCall,
        directories: &[std::path::PathBuf],
        access: ToolAccess,
    ) -> Result<ApprovedScope, AgentError> {
        if self.authorizes_helper_patch(access, call.tool()) {
            self.validate()?;
            return bounded_scope(nxa_permissions::HELPER_PATCH_SCOPE);
        }
        if self.authorizes_workspace_command(access, call.tool()) {
            self.validate()?;
            let args = parse_object_args(call)?;
            if args.len() != 1
                || !args
                    .get("argv")
                    .and_then(Value::as_array)
                    .is_some_and(|argv| argv.len() == 6 && argv.iter().all(Value::is_string))
            {
                return Err(policy_error(
                    ErrorCategory::PermissionDenied,
                    "Windows workspace commands require fixed PowerShell argv",
                ));
            }
            // Bind the very same command scope as a strict call. The MXC
            // port still verifies its exact image, flags and launch policy.
            return self.approval_scope(call);
        }
        if self.authorizes_project_create(access, call.tool()) {
            self.validate()?;
            let args = parse_object_args(call)?;
            let raw = args
                .get("path")
                .and_then(Value::as_str)
                .filter(|path| *path != ".")
                .ok_or_else(invalid_project_creation)?;
            if args.len() != 2 || !args.get("content").is_some_and(Value::is_string) {
                return Err(invalid_project_creation());
            }
            let path = normalize_project_path(raw)?;
            return bounded_scope(
                &nxa_permissions::file_scope(std::path::Path::new(&path))
                    .map_err(|_| invalid_project_creation())?,
            );
        }
        if self.authorizes_exploration(access, call.tool()) {
            self.validate()?;
            return bounded_scope("delegate:explore");
        }
        if self.container {
            self.validate_container_call(call, access)?;
            return bounded_scope("/workspace");
        }
        if !self.is_development() {
            return self.authorize(call);
        }
        if self.call_requires_approval(call, directories, access)? {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "external directory needs approval",
            ));
        }
        self.approval_scope(call)
    }

    pub fn approval_directory(
        &self,
        call: &ToolCall,
    ) -> Result<Option<std::path::PathBuf>, AgentError> {
        let Some(policy) = &self.development else {
            return Ok(None);
        };
        self.development_target(call)?
            .filter(|path| !policy.is_automatic(path))
            .map_or(Ok(None), |path| Ok(policy.directory(&path).ok()))
    }

    fn development_target(
        &self,
        call: &ToolCall,
    ) -> Result<Option<std::path::PathBuf>, AgentError> {
        self.validate()?;
        if call.tool().revision() != self.revision {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "tool revision does not match the policy revision",
            ));
        }
        let policy = self.development.as_ref().ok_or_else(|| {
            policy_error(ErrorCategory::Internal, "development policy is unavailable")
        })?;
        let args = parse_object_args(call)?;
        let value = match call.tool().name() {
            "host_read" | "host_list" | "host_search" | "host_write" | "host_patch" => {
                args.get("path")
            }
            "host_exec" => {
                let Some(value) = args.get("write_dir") else {
                    return Ok(None);
                };
                Some(value)
            }
            _ => return Ok(None),
        };
        let path = value.and_then(Value::as_str).ok_or_else(|| {
            policy_error(
                ErrorCategory::PermissionDenied,
                "tool path argument is invalid",
            )
        })?;
        let target = policy
            .resolve(path)
            .map_err(|message| policy_error(ErrorCategory::PermissionDenied, message))?;
        if call.tool().name() == "host_exec" && !target.is_dir() {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "exec write directory must exist",
            ));
        }
        Ok(Some(target))
    }

    fn validate_container_call(
        &self,
        call: &ToolCall,
        access: ToolAccess,
    ) -> Result<(), AgentError> {
        self.validate()?;
        let expected_revision = if call.tool().name() == "host_exec" {
            M0_REVISION + 2
        } else {
            M0_REVISION
        };
        if call.tool().revision() != expected_revision {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "tool revision does not match the container policy",
            ));
        }
        let expected = match call.tool().name() {
            "host_read" | "host_list" | "host_search" => ToolAccess::Read,
            "host_write" | "host_patch" => ToolAccess::Mutation,
            "host_exec" => ToolAccess::Process,
            _ => {
                return Err(policy_error(
                    ErrorCategory::PermissionDenied,
                    "tool is not registered by the container backend",
                ));
            }
        };
        if access != expected {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "container tool classification is invalid",
            ));
        }
        parse_object_args(call)?;
        Ok(())
    }

    /// Builds a validated policy, rejecting anything but the exact M0
    /// revision and the automatic read/search/archive set.
    pub fn try_new(auto_tools: Vec<String>, revision: u32) -> Result<Self, AgentError> {
        let policy = Self::new(auto_tools, revision);
        policy.validate()?;
        Ok(policy)
    }

    /// Validates the policy boundary: exact [`M0_REVISION`], and only
    /// `host_read`/`host_list`/`host_search`/`host_archive` may be automatic.
    /// An invalid policy fails
    /// closed in [`Self::authorize`] and [`Self::approval_scope`], so a
    /// custom set that names `host_write`/`host_exec` can never widen
    /// automatic execution. Diagnostics are static and never interpolate
    /// tool names or arguments.
    pub fn validate(&self) -> Result<(), AgentError> {
        if self.container {
            if self.revision != M0_REVISION || self.development.is_some() {
                return Err(policy_error(
                    ErrorCategory::InvalidInput,
                    "container policy configuration is invalid",
                ));
            }
            return Ok(());
        }
        if self.revision != M0_REVISION {
            return Err(policy_error(
                ErrorCategory::InvalidInput,
                "policy revision is not the M0 revision",
            ));
        }
        if self.auto_tools.iter().any(|name| !is_auto_read_tool(name)) {
            return Err(policy_error(
                ErrorCategory::InvalidInput,
                "policy auto-approved tool set is invalid",
            ));
        }
        Ok(())
    }

    /// Returns true when the registered tool requires an approval grant before
    /// dispatch, from its host-registration `access` category.
    ///
    /// Under the strict policy, every non-read category requires approval.
    /// Explicit host-built policies may allow specific scoped tools.
    /// A [`ToolAccess::Read`] tool requires approval unless the host
    /// allowlist names it; even then, [`Self::authorize`] still refuses
    /// automatic execution unless the arguments resolve to a valid resource
    /// scope. This is the admission-time classification only; it is not the
    /// authorization boundary.
    #[must_use]
    pub fn requires_approval(&self, access: ToolAccess, tool: &ToolId) -> bool {
        if (self.authorizes_exploration(access, tool)
            || self.authorizes_helper_patch(access, tool)
            || self.authorizes_project_create(access, tool)
            || self.authorizes_workspace_command(access, tool))
            && self.validate().is_ok()
        {
            return false;
        }
        access != ToolAccess::Read || !self.auto_tools.iter().any(|name| name == tool.name())
    }

    /// Returns the policy revision bound into approval grants.
    #[must_use]
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// Authorizes one automatic scoped read/search and returns its exact
    /// approved resource scope.
    ///
    /// Fail-closed sequence:
    /// 1. the policy itself must validate (exact M0 revision, only the
    ///    scoped reads/search and `host_archive` automatic);
    /// 2. the call's tool revision must equal the policy revision;
    /// 3. the tool must be automatic;
    /// 4. arguments must pass the strict JSON parse (duplicate keys and
    ///    depth/node/byte budgets rejected). Path tools require a canonical
    ///    logical project-relative path; reads also allow bounded integer
    ///    byte-page `offset` and `limit`; searches require a nonempty `query`;
    ///    archive retrieval requires a bounded call reference and optional
    ///    query or byte range.
    ///
    /// A refusal returns a static diagnostic and never interpolates the
    /// rejected arguments. The returned scope is `read:<path>`,
    /// `search:<path>`, or `archive:<call>`. No filesystem or symlink claim
    /// is made.
    pub fn authorize(&self, call: &ToolCall) -> Result<ApprovedScope, AgentError> {
        if self.container {
            let access = match call.tool().name() {
                "host_read" | "host_list" | "host_search" => ToolAccess::Read,
                "host_write" | "host_patch" => ToolAccess::Mutation,
                "host_exec" => ToolAccess::Process,
                _ => ToolAccess::Unknown,
            };
            self.validate_container_call(call, access)?;
            return bounded_scope("/workspace");
        }
        self.validate()?;
        if call.tool().revision() != self.revision {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "tool revision does not match the policy revision",
            ));
        }
        let name = call.tool().name();
        if self.requires_approval(ToolAccess::Read, call.tool()) || !is_auto_read_tool(name) {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "tool is not authorized for automatic execution",
            ));
        }
        let args = parse_object_args(call)?;
        if name == "host_archive" {
            let output_ref = validate_archive_arguments(&args)?;
            return bounded_scope(&format!("archive:{output_ref}"));
        }
        let valid_args = if name == "host_read" {
            args.keys()
                .all(|key| matches!(key.as_str(), "path" | "offset" | "limit"))
                && args.get("offset").is_none_or(|value| {
                    value
                        .as_u64()
                        .is_some_and(|offset| offset <= i64::MAX as u64)
                })
                && args.get("limit").is_none_or(|value| {
                    value
                        .as_u64()
                        .is_some_and(|limit| (4..=16384).contains(&limit))
                })
        } else {
            args.len() == if name == "host_search" { 2 } else { 1 }
        };
        if !valid_args {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "automatic tool arguments are not a canonical path",
            ));
        }
        let Some(Value::String(raw_path)) = args.get("path") else {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "automatic tool arguments are not a canonical path",
            ));
        };
        if raw_path == "." && name == "host_read" {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "tool path contains a parent traversal",
            ));
        }
        let path = normalize_project_path(raw_path)?;
        if name == "host_search"
            && !matches!(args.get("query"), Some(Value::String(query)) if !query.is_empty())
        {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "automatic tool arguments are not a canonical path",
            ));
        }
        let prefix = match name {
            "host_search" => "search:",
            "host_list" => "list:",
            _ => "read:",
        };
        bounded_scope(&format!("{prefix}{path}"))
    }

    /// Resolves the exact bounded action resource for a call that requires
    /// confirmation:
    /// - `path:<canonical path>` when the arguments carry a logical
    ///   project-relative `path` string;
    /// - `command:<escaped command text>` when they carry a non-empty
    ///   `command` string or `argv` string/string-array;
    /// - `tool:<name>` otherwise and for host command plugins, whose input
    ///   fields do not describe built-in operation scopes.
    ///
    /// This only describes the resource; whether confirmation is required
    /// depends on the policy. The returned scope never authorizes execution by itself,
    /// and no filesystem or symlink claim is made. A command label that
    /// cannot fit the scope bound whole is refused, never truncated: an
    /// approval prompt must not make two different commands look identical.
    pub fn approval_scope(&self, call: &ToolCall) -> Result<ApprovedScope, AgentError> {
        self.validate()?;
        if self.authorizes_exploration(ToolAccess::Read, call.tool()) {
            return bounded_scope("delegate:explore");
        }
        if self.container {
            let access = match call.tool().name() {
                "host_read" | "host_list" | "host_search" => ToolAccess::Read,
                "host_write" | "host_patch" => ToolAccess::Mutation,
                "host_exec" => ToolAccess::Process,
                _ => ToolAccess::Unknown,
            };
            self.validate_container_call(call, access)?;
            return bounded_scope("/workspace");
        }
        if self.is_development() {
            if call.tool().name() == "host_archive" {
                return self.authorize(call);
            }
            return match self.development_target(call)? {
                Some(path) => {
                    let scope = if call.tool().name() == "host_exec" {
                        nxa_permissions::exec_directory_scope(&path)
                    } else {
                        nxa_permissions::file_scope(&path)
                    }
                    .map_err(|message| policy_error(ErrorCategory::PermissionDenied, message))?;
                    bounded_scope(&scope)
                }
                None if call.tool().name() == "host_exec" => {
                    bounded_scope(nxa_permissions::exec_workspace_scope())
                }
                None => bounded_scope(&format!("tool:{}", call.tool().name())),
            };
        }
        // Command-plugin arguments are tool data, even when their schema
        // happens to name a field `path`, `command`, or `argv`.
        if call.tool().name().starts_with("plugin_") {
            return bounded_scope(&format!("tool:{}", call.tool().name()));
        }
        let args = parse_object_args(call)?;
        if let Some(value) = args.get("path") {
            let Value::String(raw_path) = value else {
                return Err(policy_error(
                    ErrorCategory::PermissionDenied,
                    "tool path argument is invalid",
                ));
            };
            let path = normalize_project_path(raw_path)?;
            return bounded_scope(
                &nxa_permissions::file_scope(std::path::Path::new(&path))
                    .map_err(|message| policy_error(ErrorCategory::PermissionDenied, message))?,
            );
        }
        if let Some(command) = command_argument(&args)? {
            let escaped = escape_controls(&command);
            reject_secret_text(&escaped)?;
            return bounded_scope(&format!("command:{escaped}"));
        }
        bounded_scope(&format!("tool:{}", call.tool().name()))
    }

    /// Builds the complete, bounded, control-escaped, conservatively
    /// redacted preview of the exact immutable arguments for an approval
    /// notice: the tool name followed by a compact JSON object.
    ///
    /// Values under secret-suspect keys are replaced with `[redacted]` (and
    /// the key name with `[redacted-key]`); any remaining value matching the
    /// best-effort secret marker net is rejected instead of displayed. If
    /// the complete preview cannot fit [`MAX_SUMMARY_BYTES`] it is refused
    /// with a static diagnostic, never truncated. Redaction and the marker
    /// net are best-effort only: callers must pre-redact at the source, and
    /// a returned preview is not a secret-free guarantee. A preview never
    /// authorizes execution.
    pub fn approval_preview(&self, call: &ToolCall) -> Result<String, AgentError> {
        self.validate()?;
        let args = parse_object_args(call)?;
        let json = serde_json::to_string(&Value::Object(redact_object(&args))).map_err(|_| {
            policy_error(
                ErrorCategory::Internal,
                "tool arguments could not be rendered",
            )
        })?;
        let escaped = escape_controls(&json);
        reject_secret_text(&escaped)?;
        let name = call.tool().name();
        let preview = format!("{name} {escaped}");
        if preview.len() > MAX_SUMMARY_BYTES {
            return Err(policy_error(
                ErrorCategory::ResourceLimit,
                "approval preview exceeds its bound",
            ));
        }
        Ok(preview)
    }

    pub(crate) fn tool_started_preview(&self, call: &ToolCall) -> Result<String, AgentError> {
        match self.approval_preview(call) {
            Err(error)
                if error.category() == ErrorCategory::ResourceLimit
                    && call.tool().name() == "delegate_start" => {}
            result => return result,
        }
        // A display-only summary, never used as the exact approval preview.
        // The full argument preview already passed the secret check above.
        let args = parse_object_args(call)?;
        let role = match args.get("role").and_then(Value::as_str) {
            Some("explore") => "explore",
            Some("propose") => "propose",
            Some("edit") => "edit",
            _ => "",
        };
        let task = args
            .get("task")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let end = task.floor_char_boundary(task.len().min(120));
        let suffix = if end < task.len() { "…" } else { "" };
        let json = serde_json::json!({
            "role": role, "task": format!("{}{suffix}", &task[..end]), "task_preview": true,
        });
        let escaped = escape_controls(&json.to_string());
        reject_secret_text(&escaped)?;
        Ok(format!("delegate_start {escaped}"))
    }
}

/// Parses the immutable argument text as a JSON object with the strict
/// workspace validator, which rejects duplicate keys and enforces depth,
/// node, and byte budgets. Diagnostics are static; the rejected text is
/// never carried.
fn parse_object_args(call: &ToolCall) -> Result<Map<String, Value>, AgentError> {
    let value = parse_object(call.args().as_str(), Limits::M0_TEST_ARG_ASSEMBLY_BYTES)?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(policy_error(
            ErrorCategory::InvalidInput,
            "tool arguments are not a JSON object",
        )),
    }
}

fn invalid_project_creation() -> AgentError {
    policy_error(
        ErrorCategory::PermissionDenied,
        "project file creation requires a relative path and text content",
    )
}

/// Validates and returns a canonical logical project-relative path.
///
/// Logical scope only: no filesystem access, no symlink resolution, and no
/// check/use-race guarantee. Rejects empty paths, absolute paths, `~`
/// shorthand, parent traversal and empty components (except `.` for the jail
/// root), backslash separators or drives, Windows-invalid characters, and
/// control characters.
fn normalize_project_path(raw: &str) -> Result<String, AgentError> {
    if raw == "." {
        return Ok(raw.to_owned());
    }
    if raw.is_empty() {
        return Err(policy_error(
            ErrorCategory::PermissionDenied,
            "tool path is empty",
        ));
    }
    if raw.starts_with('/') {
        return Err(policy_error(
            ErrorCategory::PermissionDenied,
            "tool path is absolute",
        ));
    }
    if raw.starts_with('~') {
        return Err(policy_error(
            ErrorCategory::PermissionDenied,
            "tool path is outside the project scope",
        ));
    }
    if raw.contains('\\') {
        return Err(policy_error(
            ErrorCategory::PermissionDenied,
            "tool path uses backslash separators",
        ));
    }
    for ch in raw.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "tool path contains invalid characters",
            ));
        }
    }
    for component in raw.split('/') {
        match component {
            "" => {
                return Err(policy_error(
                    ErrorCategory::PermissionDenied,
                    "tool path contains an empty component",
                ));
            }
            "." | ".." => {
                return Err(policy_error(
                    ErrorCategory::PermissionDenied,
                    "tool path contains a parent traversal",
                ));
            }
            _ => {}
        }
    }
    Ok(raw.to_owned())
}

/// Returns the command text from `command`/`argv`, or `None` when neither is
/// present. A present but malformed or empty value is an explicit refusal.
fn command_argument(args: &Map<String, Value>) -> Result<Option<String>, AgentError> {
    for key in ["command", "argv"] {
        let Some(value) = args.get(key) else {
            continue;
        };
        return match value {
            Value::String(text) if !text.is_empty() => Ok(Some(text.clone())),
            Value::Array(items) if !items.is_empty() => {
                let mut parts = Vec::with_capacity(items.len());
                for item in items {
                    let Value::String(part) = item else {
                        return Err(policy_error(
                            ErrorCategory::PermissionDenied,
                            "tool command argument is invalid",
                        ));
                    };
                    parts.push(part.as_str());
                }
                Ok(Some(parts.join(" ")))
            }
            _ => Err(policy_error(
                ErrorCategory::PermissionDenied,
                "tool command argument is invalid",
            )),
        };
    }
    Ok(None)
}

/// Redacts secret-suspect object members and recurses into everything else.
fn redact_object(args: &Map<String, Value>) -> Map<String, Value> {
    args.iter()
        .map(|(key, value)| {
            if is_secret_key(key) {
                (
                    REDACTED_KEY.to_owned(),
                    Value::String(REDACTED_VALUE.to_owned()),
                )
            } else {
                (key.clone(), redact_value(value))
            }
        })
        .collect()
}

/// Recursively redacts secret-suspect object members inside a value. Arrays
/// carry no key context and recurse element-wise.
fn redact_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(redact_object(map)),
        Value::Array(items) => Value::Array(items.iter().map(redact_value).collect()),
        other => other.clone(),
    }
}

/// Conservative key-name check; any substring match marks the member
/// secret-bearing.
fn is_secret_key(key: &str) -> bool {
    let lowered = key.to_ascii_lowercase();
    SECRET_KEY_MARKERS
        .iter()
        .any(|marker| lowered.contains(marker))
}

/// Rejects text carrying best-effort secret markers. Callers must not treat a
/// pass as proof of secret-freedom.
pub(crate) fn reject_secret_text(text: &str) -> Result<(), AgentError> {
    let lowered = text.to_ascii_lowercase();
    if SECRET_VALUE_MARKERS
        .iter()
        .any(|marker| lowered.contains(marker))
    {
        return Err(policy_error(
            ErrorCategory::PermissionDenied,
            "tool arguments may contain secret material",
        ));
    }
    Ok(())
}

/// Escapes every control character (including `DEL` and C1 controls that
/// `serde_json` leaves raw) as `\uXXXX`, so returned text never contains raw
/// control bytes.
fn escape_controls(text: &str) -> String {
    if !text.chars().any(char::is_control) {
        return text.to_owned();
    }
    use std::fmt::Write as _;
    let mut escaped = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        if ch.is_control() {
            let _ = write!(escaped, "\\u{:04x}", ch as u32);
        } else {
            escaped.push(ch);
        }
    }
    escaped
}

/// Builds a bounded scope. An over-long resource is refused with a static
/// diagnostic; the rejected text is never truncated or echoed.
fn bounded_scope(text: &str) -> Result<ApprovedScope, AgentError> {
    if text.len() > MAX_SCOPE_BYTES {
        return Err(policy_error(
            ErrorCategory::ResourceLimit,
            "tool resource scope exceeds its bound",
        ));
    }
    ApprovedScope::new(text).map_err(|_| {
        policy_error(
            ErrorCategory::Internal,
            "tool resource scope could not be built",
        )
    })
}

/// Returns true only for the M0 automatic read/search/archive tools.
fn is_auto_read_tool(name: &str) -> bool {
    AUTO_READ_TOOLS.contains(&name)
}

fn validate_archive_arguments(args: &Map<String, Value>) -> Result<String, AgentError> {
    if args
        .keys()
        .any(|key| !matches!(key.as_str(), "output_ref" | "query" | "offset" | "limit"))
    {
        return Err(policy_error(
            ErrorCategory::PermissionDenied,
            "automatic archive arguments are invalid",
        ));
    }
    let Some(Value::String(output_ref)) = args.get("output_ref") else {
        return Err(policy_error(
            ErrorCategory::PermissionDenied,
            "automatic archive arguments are invalid",
        ));
    };
    if output_ref.is_empty()
        || output_ref.len() > 64
        || !output_ref
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(policy_error(
            ErrorCategory::PermissionDenied,
            "automatic archive arguments are invalid",
        ));
    }
    if let Some(query) = args.get("query") {
        if args.contains_key("offset")
            || args.contains_key("limit")
            || !matches!(query, Value::String(query) if !query.is_empty() && query.len() <= 512 && !query.contains('\0'))
        {
            return Err(policy_error(
                ErrorCategory::PermissionDenied,
                "automatic archive arguments are invalid",
            ));
        }
    } else if args.get("offset").is_some_and(|value| {
        !value
            .as_u64()
            .is_some_and(|offset| offset <= i64::MAX as u64)
    }) || args.get("limit").is_some_and(|value| {
        !value
            .as_u64()
            .is_some_and(|limit| (4..=16384).contains(&limit))
    }) {
        return Err(policy_error(
            ErrorCategory::PermissionDenied,
            "automatic archive arguments are invalid",
        ));
    }
    Ok(output_ref.clone())
}

/// Builds a static, marker-safe policy diagnostic.
fn policy_error(category: ErrorCategory, message: &'static str) -> AgentError {
    AgentError::new(category, message, RetryGuidance::DoNotRetry)
        .expect("static safe policy message builds")
}

#[cfg(test)]
mod tests {
    use super::*;
    use nxa_core::{CallId, NormalizedArgs, RunId, TurnId};
    use nxa_validation::{MAX_ARGS_DEPTH, MAX_ARGS_NODES};

    fn call(tool: &str, revision: u32, args: &str) -> ToolCall {
        ToolCall::new(
            RunId::new("run-1").expect("valid"),
            TurnId::new("turn-1").expect("valid"),
            CallId::new("call-1").expect("valid"),
            ToolId::new(tool, revision).expect("valid"),
            NormalizedArgs::new(args).expect("valid args build"),
        )
    }

    #[test]
    fn scoped_reads_are_automatic_mutations_require_confirmation() {
        let policy = Policy::m0_test();
        let read = ToolId::new("host_read", M0_REVISION).expect("valid");
        let search = ToolId::new("host_search", M0_REVISION).expect("valid");
        let write = ToolId::new("host_write", M0_REVISION).expect("valid");
        let exec = ToolId::new("host_exec", M0_REVISION).expect("valid");
        assert!(!policy.requires_approval(ToolAccess::Read, &read));
        assert!(!policy.requires_approval(ToolAccess::Read, &search));
        assert!(policy.requires_approval(ToolAccess::Mutation, &write));
        assert!(policy.requires_approval(ToolAccess::Process, &exec));
        assert_eq!(policy.revision(), M0_REVISION);
    }

    #[test]
    fn windows_beta_automates_only_scoped_project_creation() {
        let policy = Policy::windows_beta();
        let write = call(
            "host_write",
            M0_REVISION,
            r#"{"path":"src/new.txt","content":"fixture"}"#,
        );
        assert!(
            !policy
                .call_requires_approval(&write, &[], ToolAccess::Mutation)
                .unwrap()
        );
        assert_eq!(
            policy
                .authorize_with_directories(&write, &[], ToolAccess::Mutation)
                .unwrap()
                .as_str(),
            "path:src/new.txt",
        );
        assert!(
            Policy::m0_test()
                .authorize_with_directories(&write, &[], ToolAccess::Mutation)
                .is_err()
        );
        assert!(policy.requires_approval(ToolAccess::Unknown, write.tool()));
        for name in ["host_patch", "plugin_fixture"] {
            let tool = ToolId::new(name, M0_REVISION).unwrap();
            assert!(policy.requires_approval(ToolAccess::Mutation, &tool));
            assert!(policy.requires_approval(ToolAccess::Process, &tool));
        }
        for path in [
            "../outside.txt",
            "/outside.txt",
            "C:/outside.txt",
            ".",
            "a\\b.txt",
        ] {
            let args = serde_json::json!({"path": path, "content": ""}).to_string();
            let call = call("host_write", M0_REVISION, &args);
            assert!(
                policy
                    .authorize_with_directories(&call, &[], ToolAccess::Mutation)
                    .is_err()
            );
        }
        let extra = call(
            "host_write",
            M0_REVISION,
            r#"{"path":"new.txt","content":"","overwrite":true}"#,
        );
        assert!(
            policy
                .authorize_with_directories(&extra, &[], ToolAccess::Mutation)
                .is_err()
        );
    }

    #[test]
    fn windows_workspace_exec_keeps_exact_scope_and_rejects_external_authority() {
        let policy = Policy::windows_beta();
        let strict = Policy::m0_test();
        let argv = serde_json::json!([
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Write-Output 'fixture'"
        ]);
        let args = serde_json::json!({"argv": argv});
        let exec = call("host_exec", M0_REVISION, &args.to_string());
        assert!(
            !policy
                .call_requires_approval(&exec, &[], ToolAccess::Process)
                .unwrap()
        );
        assert!(policy.requires_approval(ToolAccess::Mutation, exec.tool()));
        assert!(
            strict
                .call_requires_approval(&exec, &[], ToolAccess::Process)
                .unwrap()
        );
        assert_eq!(
            policy
                .authorize_with_directories(&exec, &[], ToolAccess::Process)
                .unwrap(),
            strict.approval_scope(&exec).unwrap()
        );
        assert!(
            policy
                .authorize_with_directories(&exec, &[], ToolAccess::Mutation)
                .is_err()
        );
        assert!(policy.approval_directory(&exec).unwrap().is_none());
        for args in [
            serde_json::json!({"argv": argv, "write_dir":"C:/elsewhere"}),
            serde_json::json!({"argv": argv, "network": true}),
            serde_json::json!({"argv": ["powershell.exe"]}),
            serde_json::json!({"command": "Write-Output 'fixture'"}),
        ] {
            let exec = call("host_exec", M0_REVISION, &args.to_string());
            assert!(
                policy
                    .authorize_with_directories(&exec, &[], ToolAccess::Process)
                    .is_err()
            );
        }
    }

    #[cfg(feature = "container")]
    #[test]
    fn container_policy_accepts_only_container_tool_contract_revisions() {
        let policy = Policy::container();
        assert!(policy.validate().is_ok());
        assert!(policy.accepts_tool_revision("host_read", M0_REVISION));
        assert!(policy.accepts_tool_revision("host_exec", M0_REVISION + 2));
        assert!(!policy.accepts_tool_revision("host_exec", M0_REVISION));
        assert!(!policy.accepts_tool_revision("host_exec", M0_REVISION + 1));
        assert!(!policy.accepts_tool_revision("host_write", M0_REVISION + 1));

        let exec = call("host_exec", M0_REVISION + 2, r#"{"argv":["true"]}"#);
        assert_eq!(
            policy
                .authorize_with_directories(&exec, &[], ToolAccess::Process)
                .expect("container exec is scoped"),
            bounded_scope("/workspace").expect("static scope")
        );
        assert!(
            policy
                .authorize_with_directories(&exec, &[], ToolAccess::Mutation)
                .is_err()
        );
    }

    #[test]
    fn access_classification_overrides_name_conventions() {
        let policy = Policy::m0_test();
        let read_named = ToolId::new("host_read", M0_REVISION).expect("valid");
        // The same allowlisted read name is refused automatic treatment under
        // any non-read registration category.
        assert!(!policy.requires_approval(ToolAccess::Read, &read_named));
        assert!(policy.requires_approval(ToolAccess::Mutation, &read_named));
        assert!(policy.requires_approval(ToolAccess::Process, &read_named));
        assert!(policy.requires_approval(ToolAccess::Unknown, &read_named));

        // A non-standard name requires approval under every category, because
        // classification alone never grants automatic execution.
        let custom = ToolId::new("custom_tool", M0_REVISION).expect("valid");
        for access in [
            ToolAccess::Read,
            ToolAccess::Mutation,
            ToolAccess::Process,
            ToolAccess::Unknown,
        ] {
            assert!(policy.requires_approval(access, &custom), "{access:?}");
        }
    }

    #[test]
    fn development_classification_keeps_project_mutations_automatic() {
        let policy = Policy::development(&std::env::temp_dir()).expect("development policy builds");
        let write = call("host_write", M0_REVISION, r#"{"path":"nxa-access-write"}"#);
        // A recognized concrete project/temp path stays automatic for a
        // mutation in development; read-only denial is enforced separately.
        assert!(
            !policy
                .call_requires_approval(&write, &[], ToolAccess::Mutation)
                .expect("a project path resolves")
        );

        // An unrecognized tool without a concrete target is conservative.
        let custom = call("custom_tool", M0_REVISION, r#"{"path":"nxa-access-write"}"#);
        assert!(
            policy
                .call_requires_approval(&custom, &[], ToolAccess::Unknown)
                .expect("no target resolves")
        );
        assert!(
            policy
                .call_requires_approval(&custom, &[], ToolAccess::Read)
                .expect("no target resolves")
        );

        // A process registration without a declared write directory stays
        // automatic in development (sandboxed exec).
        let exec = call("host_exec", M0_REVISION, r#"{"argv":["true"]}"#);
        assert!(
            !policy
                .call_requires_approval(&exec, &[], ToolAccess::Process)
                .expect("no write directory resolves")
        );
        let custom_process = call("custom_process", M0_REVISION, r#"{"argv":["true"]}"#);
        assert!(
            policy
                .call_requires_approval(&custom_process, &[], ToolAccess::Process)
                .expect("custom process has no recognized resource")
        );
    }

    #[test]
    fn policy_validation_rejects_wrong_revision_and_forbidden_auto_tools() {
        assert!(Policy::m0_test().validate().is_ok());
        assert!(
            Policy::try_new(
                vec!["host_read".to_owned(), "host_search".to_owned()],
                M0_REVISION
            )
            .is_ok()
        );
        assert!(
            Policy::try_new(Vec::new(), M0_REVISION).is_ok(),
            "an empty automatic set is conservative, not invalid"
        );
        assert!(Policy::try_new(vec!["host_write".to_owned()], M0_REVISION).is_err());
        assert!(Policy::try_new(vec!["host_exec".to_owned()], M0_REVISION).is_err());
        assert!(
            Policy::try_new(
                vec!["host_read".to_owned(), "host_exec".to_owned()],
                M0_REVISION
            )
            .is_err()
        );
        assert!(Policy::try_new(vec!["host_read".to_owned()], M0_REVISION + 1).is_err());
    }

    #[test]
    fn authorize_accepts_canonical_project_reads_and_searches() {
        let policy = Policy::m0_test();
        let read = call("host_read", M0_REVISION, r#"{"path":"src/lib.rs"}"#);
        assert_eq!(
            policy
                .authorize(&read)
                .expect("scoped read authorizes")
                .as_str(),
            "read:src/lib.rs"
        );
        let search = call(
            "host_search",
            M0_REVISION,
            r#"{"path":"crates/nxa-core/src","query":"ToolCall"}"#,
        );
        assert_eq!(
            policy
                .authorize(&search)
                .expect("scoped search authorizes")
                .as_str(),
            "search:crates/nxa-core/src"
        );
    }

    #[test]
    fn archive_retrieval_requires_an_exact_bounded_reference() {
        let policy = Policy::m0_test();
        for args in [
            r#"{"output_ref":"call-1"}"#,
            r#"{"output_ref":"call-1","offset":0,"limit":8192}"#,
            r#"{"output_ref":"call-1","query":"failure"}"#,
        ] {
            assert_eq!(
                policy
                    .authorize(&call("host_archive", M0_REVISION, args))
                    .unwrap()
                    .as_str(),
                "archive:call-1"
            );
        }
        for args in [
            r#"{"output_ref":""}"#,
            r#"{"output_ref":"../call-1"}"#,
            r#"{"output_ref":"call-1","path":"src/lib.rs"}"#,
            r#"{"output_ref":"call-1","query":"x","offset":4}"#,
            r#"{"output_ref":"call-1","limit":3}"#,
            r#"{"output_ref":"call-1","limit":16385}"#,
        ] {
            let error = policy
                .authorize(&call("host_archive", M0_REVISION, args))
                .expect_err("invalid archive arguments must be denied");
            assert_eq!(error.category(), ErrorCategory::PermissionDenied);
            assert_eq!(error.message(), "automatic archive arguments are invalid");
        }
    }

    #[test]
    fn development_archive_is_automatically_authorized_with_exact_scope() {
        let policy = Policy::development(std::path::Path::new(".")).unwrap();
        let archive = call("host_archive", M0_REVISION, r#"{"output_ref":"call-1"}"#);
        assert!(
            !policy
                .call_requires_approval(&archive, &[], ToolAccess::Read)
                .unwrap()
        );
        let scope = policy
            .authorize_with_directories(&archive, &[], ToolAccess::Read)
            .unwrap();
        assert_eq!(scope.as_str(), "archive:call-1");
        assert_eq!(policy.approval_scope(&archive).unwrap(), scope);
        assert!(
            policy
                .call_requires_approval(&archive, &[], ToolAccess::Mutation)
                .unwrap()
        );
        let invalid = call("host_archive", M0_REVISION, r#"{"output_ref":"../x"}"#);
        assert!(
            policy
                .call_requires_approval(&invalid, &[], ToolAccess::Read)
                .is_err()
        );
    }

    #[test]
    fn strict_read_pages_accept_only_bounded_integer_arguments() {
        let policy = Policy::m0_test();
        for args in [
            r#"{"path":"src/lib.rs","offset":0}"#,
            r#"{"path":"src/lib.rs","limit":4}"#,
            r#"{"path":"src/lib.rs","offset":9223372036854775807,"limit":16384}"#,
        ] {
            assert_eq!(
                policy
                    .authorize(&call("host_read", M0_REVISION, args))
                    .unwrap()
                    .as_str(),
                "read:src/lib.rs"
            );
        }
        for args in [
            r#"{"path":"src/lib.rs","offset":-1}"#,
            r#"{"path":"src/lib.rs","offset":0.5}"#,
            r#"{"path":"src/lib.rs","offset":9223372036854775808}"#,
            r#"{"path":"src/lib.rs","limit":3}"#,
            r#"{"path":"src/lib.rs","limit":16385}"#,
            r#"{"path":"src/lib.rs","limit":4.5}"#,
            r#"{"path":"src/lib.rs","limit":null}"#,
            r#"{"path":"src/lib.rs","offset":true}"#,
            r#"{"path":"src/lib.rs","offset":0,"recursive":true}"#,
            r#"{"path":"../outside","offset":0,"limit":4}"#,
            r#"{"path":"src/lib.rs","offset":0,"offset":1}"#,
            r#"{"offset":0,"limit":4}"#,
        ] {
            assert!(
                policy
                    .authorize(&call("host_read", M0_REVISION, args))
                    .is_err(),
                "{args}"
            );
        }
    }

    #[test]
    fn authorize_rejects_non_project_paths_and_ambiguous_arguments() {
        let policy = Policy::m0_test();
        for args in [
            r#"{"path":""}"#,
            r#"{"path":"/etc/passwd"}"#,
            r#"{"path":".."}"#,
            r#"{"path":"src/../etc"}"#,
            r#"{"path":"..\\windows"}"#,
            r#"{"path":"C:\\Users"}"#,
            r#"{"path":"\\\\server\\share"}"#,
            r#"{"path":"src\\lib.rs"}"#,
            r#"{"path":"C:/Users"}"#,
            r#"{"path":"~/secrets"}"#,
            r#"{"path":"src//lib.rs"}"#,
            r#"{"path":"./src"}"#,
            r#"{"path":"src/"}"#,
            r#"{"path":"src/lib.rs:stream"}"#,
            r#"{"path":"src/\u0001lib.rs"}"#,
            r#"{"path":5}"#,
            r#"{"path":"src","recursive":true}"#,
            r#"{"path":"/etc/passwd","path":"src"}"#,
            r#"{"path":"src","path":"/etc/passwd"}"#,
            r#"{}"#,
            r#"{oops}"#,
        ] {
            let denied = call("host_read", M0_REVISION, args);
            assert!(
                policy.authorize(&denied).is_err(),
                "must refuse automatic execution for {args}"
            );
        }
    }

    #[test]
    fn duplicate_path_keys_are_rejected_never_last_wins() {
        let policy = Policy::m0_test();
        let out_of_scope_first = call(
            "host_read",
            M0_REVISION,
            r#"{"path":"/etc/passwd","path":"src"}"#,
        );
        let safe_first = call(
            "host_read",
            M0_REVISION,
            r#"{"path":"src","path":"/etc/passwd"}"#,
        );
        for duplicate in [out_of_scope_first, safe_first] {
            let error = policy
                .authorize(&duplicate)
                .expect_err("duplicate path keys are ambiguous");
            assert_eq!(error.category(), ErrorCategory::InvalidInput);
            assert!(
                error.message().contains("duplicate"),
                "the strict parser must reject the duplicate, not apply last-key-wins"
            );
        }

        let scope_duplicate = call(
            "host_write",
            M0_REVISION,
            r#"{"path":"/etc/passwd","path":"src"}"#,
        );
        assert!(policy.approval_scope(&scope_duplicate).is_err());
        let preview_duplicate = call("host_write", M0_REVISION, r#"{"path":"src","path":"src"}"#);
        assert!(policy.approval_preview(&preview_duplicate).is_err());
    }

    #[test]
    fn ambiguous_or_oversized_json_is_rejected_before_policy_decisions() {
        let policy = Policy::m0_test();

        let mut nested = String::new();
        for _ in 0..=MAX_ARGS_DEPTH {
            nested.push('[');
        }
        for _ in 0..=MAX_ARGS_DEPTH {
            nested.push(']');
        }
        let deep = call("host_read", M0_REVISION, &format!(r#"{{"a":{nested}}}"#));
        assert!(policy.authorize(&deep).is_err());

        let items = vec!["0"; MAX_ARGS_NODES].join(",");
        let wide = call("host_read", M0_REVISION, &format!(r#"{{"a":[{items}]}}"#));
        assert!(policy.authorize(&wide).is_err());
    }

    #[test]
    fn authorize_requires_exact_revision_and_an_explicit_auto_set() {
        let policy = Policy::m0_test();
        let wrong_revision = call("host_read", M0_REVISION + 1, r#"{"path":"src"}"#);
        assert!(policy.authorize(&wrong_revision).is_err());

        let closed = Policy::try_new(Vec::new(), M0_REVISION).expect("conservative policy builds");
        let read = call("host_read", M0_REVISION, r#"{"path":"src"}"#);
        assert!(closed.authorize(&read).is_err());
    }

    #[test]
    fn invalid_custom_auto_sets_cannot_bypass_authorization() {
        let write = call("host_write", M0_REVISION, r#"{"path":"dst"}"#);
        let exec = call("host_exec", M0_REVISION, r#"{"argv":"run"}"#);
        let read = call("host_read", M0_REVISION, r#"{"path":"src"}"#);

        let custom_write = Policy::new(vec!["host_write".to_owned()], M0_REVISION);
        // A mutation registration always requires approval, even when a custom
        // (invalid) allowlist names its tool; authorize is still the boundary.
        assert!(custom_write.requires_approval(ToolAccess::Mutation, write.tool()));
        assert!(custom_write.authorize(&write).is_err());

        let custom_exec = Policy::new(vec!["host_exec".to_owned()], M0_REVISION);
        assert!(custom_exec.authorize(&exec).is_err());

        let wrong_revision = Policy::new(vec!["host_read".to_owned()], M0_REVISION + 1);
        assert!(wrong_revision.authorize(&read).is_err());

        assert!(Policy::m0_test().authorize(&write).is_err());
        assert!(Policy::m0_test().authorize(&exec).is_err());
    }

    #[test]
    fn approval_scope_resolves_paths_commands_and_tool_fallback() {
        let policy = Policy::m0_test();

        let write = call(
            "host_write",
            M0_REVISION,
            r#"{"path":"dst/file.txt","content":"hi"}"#,
        );
        assert_eq!(
            policy
                .approval_scope(&write)
                .expect("path scope resolves")
                .as_str(),
            "path:dst/file.txt"
        );

        let exec = call("host_exec", M0_REVISION, r#"{"argv":"run --flag"}"#);
        let scope = policy
            .approval_scope(&exec)
            .expect("command scope resolves");
        assert!(scope.as_str().starts_with("command:"));
        assert!(scope.as_str().contains("run --flag"));

        let array_exec = call("host_exec", M0_REVISION, r#"{"argv":["git","status"]}"#);
        assert_eq!(
            policy
                .approval_scope(&array_exec)
                .expect("argv scope resolves")
                .as_str(),
            "command:git status"
        );

        let other = call("host_write", M0_REVISION, r#"{"content":"hi"}"#);
        assert_eq!(
            policy
                .approval_scope(&other)
                .expect("fallback scope resolves")
                .as_str(),
            "tool:host_write"
        );

        let traversal = call("host_write", M0_REVISION, r#"{"path":"../outside"}"#);
        assert!(
            policy.approval_scope(&traversal).is_err(),
            "a traversal path cannot be scoped exactly"
        );

        let malformed = call("host_exec", M0_REVISION, r#"{"argv":[]}"#);
        assert!(policy.approval_scope(&malformed).is_err());
    }

    #[test]
    fn approval_scope_rejects_secret_command_text() {
        let policy = Policy::m0_test();
        let secret = call("host_exec", M0_REVISION, r#"{"argv":"echo sk-live-0000"}"#);
        assert!(
            policy.approval_scope(&secret).is_err(),
            "secret-bearing command text is refused, never displayed"
        );
    }

    #[test]
    fn action_bounds_are_exact_and_refusals_are_static() {
        let policy = Policy::m0_test();

        let prefix = "command:";
        let exact = "q".repeat(MAX_SCOPE_BYTES - prefix.len());
        let accepted = call(
            "host_exec",
            M0_REVISION,
            &format!(r#"{{"argv":"{exact}"}}"#),
        );
        let scope = policy
            .approval_scope(&accepted)
            .expect("an exactly bound scope is accepted");
        assert_eq!(scope.as_str().len(), MAX_SCOPE_BYTES);
        assert!(scope.as_str().starts_with(prefix));

        let over = "q".repeat(MAX_SCOPE_BYTES - prefix.len() + 1);
        let refused = call("host_exec", M0_REVISION, &format!(r#"{{"argv":"{over}"}}"#));
        let error = policy
            .approval_scope(&refused)
            .expect_err("an over-bound scope is refused");
        assert_eq!(error.message(), "tool resource scope exceeds its bound");
        assert!(!error.message().contains('q'), "refusals never echo input");

        // Preview boundary: "host_exec " (10) plus `{"argv":"<n>"}` (n + 11)
        // equals 1024 at n = 1003.
        let fixed = "host_exec ".len() + r#"{"argv":""}"#.len();
        let exact_n = MAX_SUMMARY_BYTES - fixed;
        let exact_args = format!(r#"{{"argv":"{}"}}"#, "q".repeat(exact_n));
        let accepted = call("host_exec", M0_REVISION, &exact_args);
        let preview = policy
            .approval_preview(&accepted)
            .expect("an exactly bound preview is accepted");
        assert_eq!(preview.len(), MAX_SUMMARY_BYTES);

        let over_args = format!(r#"{{"argv":"{}"}}"#, "q".repeat(exact_n + 1));
        let refused = call("host_exec", M0_REVISION, &over_args);
        let error = policy
            .approval_preview(&refused)
            .expect_err("an over-bound preview is refused");
        assert_eq!(error.message(), "approval preview exceeds its bound");
        assert!(!error.message().contains('q'), "refusals never echo input");
    }

    #[test]
    fn helper_start_has_a_bounded_task_summary_without_weakening_approval_preview() {
        let policy = Policy::m0_test();
        let task = format!("Inspect the parser: {}", "界".repeat(400));
        let args = serde_json::json!({"role":"explore","task":task});
        let helper = call("delegate_start", M0_REVISION, &args.to_string());
        assert!(policy.approval_preview(&helper).is_err());
        let preview = policy.tool_started_preview(&helper).unwrap();
        let summary: Value =
            serde_json::from_str(preview.strip_prefix("delegate_start ").unwrap()).unwrap();
        assert_eq!(summary["role"], "explore");
        assert_eq!(summary["task_preview"], true);
        let text = summary["task"].as_str().unwrap();
        assert!(text.starts_with("Inspect the parser: "));
        assert!(text.ends_with('…'));
        assert!(preview.len() < MAX_SUMMARY_BYTES);
    }

    #[test]
    fn oversized_actions_are_refused_not_truncated_into_ambiguous_labels() {
        let policy = Policy::m0_test();

        // Two commands share their whole visible prefix and differ only past
        // the scope bound. Both must be refused; a truncated label would
        // have made them indistinguishable and approvable.
        let shared = "q".repeat(MAX_SCOPE_BYTES);
        let first = call(
            "host_exec",
            M0_REVISION,
            &format!(r#"{{"argv":"{shared}A"}}"#),
        );
        let second = call(
            "host_exec",
            M0_REVISION,
            &format!(r#"{{"argv":"{shared}B"}}"#),
        );
        let first_error = policy
            .approval_scope(&first)
            .expect_err("oversized command is refused");
        let second_error = policy
            .approval_scope(&second)
            .expect_err("oversized command is refused");
        assert_eq!(first_error.message(), second_error.message());
        assert!(!first_error.message().contains('q'));

        // Same for argument previews that differ only past the preview bound.
        let shared = "q".repeat(MAX_SUMMARY_BYTES);
        let first = call(
            "host_write",
            M0_REVISION,
            &format!(r#"{{"content":"{shared}A"}}"#),
        );
        let second = call(
            "host_write",
            M0_REVISION,
            &format!(r#"{{"content":"{shared}B"}}"#),
        );
        let first_error = policy
            .approval_preview(&first)
            .expect_err("oversized preview is refused");
        let second_error = policy
            .approval_preview(&second)
            .expect_err("oversized preview is refused");
        assert_eq!(first_error.message(), second_error.message());
        assert!(!first_error.message().contains('q'));
    }

    #[test]
    fn approval_preview_is_escaped_and_redacted() {
        let policy = Policy::m0_test();

        let write = call(
            "host_write",
            M0_REVISION,
            r#"{"path":"dst","password":"hunter2","token":"abc","mode":"w"}"#,
        );
        let preview = policy.approval_preview(&write).expect("preview builds");
        assert!(preview.starts_with("host_write "));
        assert!(preview.contains(REDACTED_VALUE));
        assert!(preview.contains(REDACTED_KEY));
        assert!(!preview.contains("hunter2"));
        assert!(!preview.contains("abc"));
        assert!(preview.contains("dst"));
        assert!(preview.contains("mode"));
        assert!(preview.len() <= MAX_SUMMARY_BYTES);
        assert!(!preview.chars().any(char::is_control));

        let nested = call(
            "host_write",
            M0_REVISION,
            r#"{"headers":{"authorization":"Bearer abc123"},"path":"dst"}"#,
        );
        let preview = policy
            .approval_preview(&nested)
            .expect("nested redaction builds");
        assert!(preview.contains(REDACTED_VALUE));
        assert!(!preview.contains("abc123"));

        let control = call("host_read", M0_REVISION, r#"{"path":"src/\u0001lib.rs"}"#);
        let preview = policy.approval_preview(&control).expect("preview builds");
        assert!(preview.contains("\\u0001"));
        assert!(!preview.chars().any(char::is_control));

        let leak = call("host_read", M0_REVISION, r#"{"note":"sk-live-0000"}"#);
        assert!(
            policy.approval_preview(&leak).is_err(),
            "secret-looking values are refused, not displayed"
        );
    }

    #[test]
    fn approval_helpers_fail_closed_on_invalid_policy_and_arguments() {
        let policy = Policy::m0_test();
        let malformed = call("host_write", M0_REVISION, r#"{oops}"#);
        assert!(policy.approval_scope(&malformed).is_err());
        assert!(policy.approval_preview(&malformed).is_err());

        let invalid = Policy::new(vec!["host_write".to_owned()], M0_REVISION);
        let write = call("host_write", M0_REVISION, r#"{"path":"dst"}"#);
        assert!(invalid.approval_scope(&write).is_err());
        assert!(invalid.approval_preview(&write).is_err());
    }
}

/// Private-branch coverage unreachable from the public integration surface:
/// the field layout and constants, the static diagnostic builder, and every
/// branch of the path, command, redaction, escaping, scope, and parse
/// helpers. Deterministic: fixed inputs only, no clock, no I/O, no threads.
#[cfg(test)]
mod cov_policy_private {
    use super::*;
    use nxa_core::{CallId, NormalizedArgs, RunId, TurnId};
    use nxa_validation::{MAX_ARGS_DEPTH, MAX_ARGS_NODES};

    fn call(tool: &str, revision: u32, args: &str) -> ToolCall {
        ToolCall::new(
            RunId::new("run-1").expect("valid"),
            TurnId::new("turn-1").expect("valid"),
            CallId::new("call-1").expect("valid"),
            ToolId::new(tool, revision).expect("valid"),
            NormalizedArgs::new(args).expect("valid args build"),
        )
    }

    fn text(value: &str) -> Value {
        Value::String(value.to_owned())
    }

    fn object(pairs: &[(&str, Value)]) -> Map<String, Value> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    }

    fn assert_invalid<T: std::fmt::Debug>(result: Result<T, AgentError>, message: &str) {
        let error = result.expect_err("invalid input must be rejected");
        assert_eq!(error.category(), ErrorCategory::InvalidInput);
        assert_eq!(error.retry(), RetryGuidance::DoNotRetry);
        assert_eq!(error.message(), message);
    }

    fn assert_denied<T: std::fmt::Debug>(result: Result<T, AgentError>, message: &str) {
        let error = result.expect_err("a deviation must be denied");
        assert_eq!(error.category(), ErrorCategory::PermissionDenied);
        assert_eq!(error.retry(), RetryGuidance::DoNotRetry);
        assert_eq!(error.message(), message);
    }

    #[test]
    fn private_policy_fields_and_constants_pin_the_m0_set() {
        let policy = Policy::m0_test();
        assert_eq!(
            policy.auto_tools,
            vec![
                "host_read".to_owned(),
                "host_list".to_owned(),
                "host_search".to_owned(),
                "host_archive".to_owned()
            ]
        );
        assert_eq!(policy.revision, M0_REVISION);
        assert_eq!(
            AUTO_READ_TOOLS,
            ["host_read", "host_list", "host_search", "host_archive"].as_slice()
        );
        assert_eq!(REDACTED_VALUE, "[redacted]");
        assert_eq!(REDACTED_KEY, "[redacted-key]");
        assert!(SECRET_KEY_MARKERS.contains(&"password"));
        assert!(SECRET_KEY_MARKERS.contains(&"api_key"));
        assert!(SECRET_VALUE_MARKERS.contains(&"-----begin"));
        assert!(SECRET_VALUE_MARKERS.contains(&"client_secret"));

        let custom = Policy::new(vec!["host_read".to_owned()], M0_REVISION + 1);
        assert_eq!(custom.auto_tools, vec!["host_read".to_owned()]);
        assert_eq!(custom.revision, M0_REVISION + 1);
        let empty = Policy::new(Vec::new(), M0_REVISION);
        assert!(empty.auto_tools.is_empty());
    }

    #[test]
    fn policy_error_builds_static_do_not_retry_diagnostics() {
        let denied = policy_error(ErrorCategory::PermissionDenied, "cov private denial");
        assert_eq!(denied.category(), ErrorCategory::PermissionDenied);
        assert_eq!(denied.message(), "cov private denial");
        assert_eq!(denied.retry(), RetryGuidance::DoNotRetry);
        assert!(denied.correlation().is_empty());

        let invalid = policy_error(ErrorCategory::InvalidInput, "cov private invalid");
        assert_eq!(invalid.category(), ErrorCategory::InvalidInput);
        assert_eq!(invalid.retry(), RetryGuidance::DoNotRetry);
    }

    #[test]
    fn normalize_project_path_accepts_canonical_names_and_refuses_each_shape() {
        for raw in [
            "a",
            "src/lib.rs",
            "a-b_c.d/e",
            "src/日本語.rs",
            "src/my file.txt",
        ] {
            assert_eq!(
                normalize_project_path(raw).expect("canonical path accepted"),
                raw
            );
        }

        let cases: &[(&str, &str)] = &[
            ("", "tool path is empty"),
            ("/etc/passwd", "tool path is absolute"),
            ("/", "tool path is absolute"),
            ("~", "tool path is outside the project scope"),
            ("~/secrets", "tool path is outside the project scope"),
            ("~user/x", "tool path is outside the project scope"),
            ("src\\lib.rs", "tool path uses backslash separators"),
            ("C:\\Users", "tool path uses backslash separators"),
            ("\\\\server\\share", "tool path uses backslash separators"),
            ("src/lib.rs:stream", "tool path contains invalid characters"),
            ("C:/Users", "tool path contains invalid characters"),
            ("a<b", "tool path contains invalid characters"),
            ("a>b", "tool path contains invalid characters"),
            ("a:b", "tool path contains invalid characters"),
            ("a\"b", "tool path contains invalid characters"),
            ("a|b", "tool path contains invalid characters"),
            ("a?b", "tool path contains invalid characters"),
            ("a*b", "tool path contains invalid characters"),
            ("src/\u{1}lib.rs", "tool path contains invalid characters"),
            ("src/\u{7f}lib.rs", "tool path contains invalid characters"),
            ("src/\u{85}lib.rs", "tool path contains invalid characters"),
            ("src//lib.rs", "tool path contains an empty component"),
            ("src/", "tool path contains an empty component"),
            ("..", "tool path contains a parent traversal"),
            ("src/../etc", "tool path contains a parent traversal"),
            ("src/./lib.rs", "tool path contains a parent traversal"),
        ];
        for &(raw, message) in cases {
            assert_denied(normalize_project_path(raw), message);
        }
    }

    #[test]
    fn command_argument_covers_each_present_key_shape_and_precedence() {
        assert_eq!(
            command_argument(&object(&[])).expect("absent command is allowed"),
            None
        );

        assert_eq!(
            command_argument(&object(&[("command", text("run --flag"))]))
                .expect("string command resolves"),
            Some("run --flag".to_owned())
        );
        assert_eq!(
            command_argument(&object(&[(
                "argv",
                Value::Array(vec![text("git"), text("status")]),
            )]))
            .expect("string-array argv resolves"),
            Some("git status".to_owned())
        );
        assert_eq!(
            command_argument(&object(&[("argv", text("run"))])).expect("string argv resolves"),
            Some("run".to_owned())
        );
        // `command` is inspected before `argv`, independent of map order.
        assert_eq!(
            command_argument(&object(&[
                ("argv", Value::Array(vec![text("ignored")])),
                ("command", text("first")),
            ]))
            .expect("command wins"),
            Some("first".to_owned())
        );

        for args in [
            object(&[("command", text(""))]),
            object(&[("argv", Value::Array(vec![]))]),
            object(&[("command", Value::from(5))]),
            object(&[("command", Value::Null)]),
            object(&[("command", Value::Bool(true))]),
            object(&[("argv", Value::Array(vec![Value::from(1)]))]),
            object(&[("argv", Value::Array(vec![Value::Array(vec![text("x")])]))]),
            object(&[("argv", Value::Object(Map::new()))]),
            object(&[("command", text("")), ("argv", text("run"))]),
        ] {
            assert_denied(command_argument(&args), "tool command argument is invalid");
        }
    }

    #[test]
    fn redact_object_and_value_recurse_and_collapse_secret_members() {
        let nested = object(&[("client_secret", text("s3cr3t")), ("mode", text("w"))]);
        let args = object(&[
            ("path", text("dst")),
            ("password", text("hunter2")),
            ("TOKEN", text("abc")),
            ("apiKey", text("xyz")),
            ("nested", Value::Object(nested.clone())),
            (
                "list",
                Value::Array(vec![Value::Object(nested), text("plain"), Value::from(7)]),
            ),
            ("monkey", text("contains the key marker")),
        ]);

        let redacted = redact_object(&args);
        // `path`, `nested`, and `list` carry no marker; `password`, `TOKEN`,
        // `apiKey`, and `monkey` all collapse onto the single `[redacted-key]`
        // entry, so four unique keys remain.
        assert_eq!(redacted.len(), 4);
        assert_eq!(redacted.get("path"), Some(&text("dst")));
        assert!(!redacted.contains_key("password"));
        assert!(!redacted.contains_key("TOKEN"));
        assert!(!redacted.contains_key("apiKey"));
        assert!(!redacted.contains_key("monkey"));
        assert_eq!(redacted.get(REDACTED_KEY), Some(&text(REDACTED_VALUE)));

        let nested = match redacted.get("nested") {
            Some(Value::Object(map)) => map,
            other => panic!("nested must stay an object: {other:?}"),
        };
        assert!(!nested.contains_key("client_secret"));
        assert_eq!(nested.get(REDACTED_KEY), Some(&text(REDACTED_VALUE)));
        assert_eq!(nested.get("mode"), Some(&text("w")));

        let items = match redacted.get("list") {
            Some(Value::Array(items)) => items,
            other => panic!("list must stay an array: {other:?}"),
        };
        assert_eq!(items.len(), 3);
        let first = match &items[0] {
            Value::Object(map) => map,
            other => panic!("the first list item must stay an object: {other:?}"),
        };
        assert_eq!(first.get(REDACTED_KEY), Some(&text(REDACTED_VALUE)));
        assert_eq!(items[1], text("plain"));
        assert_eq!(items[2], Value::from(7));

        assert_eq!(redact_value(&Value::from(7)), Value::from(7));
        assert_eq!(redact_value(&text("plain")), text("plain"));
        assert_eq!(redact_value(&Value::Null), Value::Null);
    }

    #[test]
    fn secret_markers_match_case_insensitively_and_substring_wise() {
        for key in [
            "password",
            "PASSWORD",
            "passwd",
            "my-secret",
            "token",
            "AUTH",
            "bearer",
            "cookie",
            "private",
            "apikey",
            "api_key",
            "session",
            "key",
            "monkey",
            "Key",
            "PASSWORD_HASH",
        ] {
            assert!(is_secret_key(key), "{key} must be secret-suspect");
        }
        for key in [
            "path", "mode", "content", "argv", "command", "list", "nested", "name", "value",
        ] {
            assert!(!is_secret_key(key), "{key} must not be secret-suspect");
        }

        assert!(reject_secret_text("plain command text").is_ok());
        assert!(reject_secret_text("").is_ok());
        for value in [
            "-----BEGIN RSA PRIVATE KEY-----",
            "Bearer abc",
            "sk-live-0000",
            "AKIA0000",
            "ghp_0000",
            "xoxb-0000",
            "password=hunter2",
            "PASSWD=hunter2",
            "SECRET=abc",
            "API_KEY=abc",
            "Apikey=abc",
            "CLIENT_SECRET=abc",
        ] {
            assert_denied(
                reject_secret_text(value),
                "tool arguments may contain secret material",
            );
        }
    }

    #[test]
    fn escape_controls_escapes_every_control_including_del_and_c1() {
        assert_eq!(escape_controls("plain"), "plain");
        assert_eq!(escape_controls("日本語"), "日本語");
        assert_eq!(escape_controls("\u{0}"), "\\u0000");
        assert_eq!(escape_controls("\u{1}"), "\\u0001");
        assert_eq!(escape_controls("\n"), "\\u000a");
        assert_eq!(escape_controls("\u{7f}"), "\\u007f");
        assert_eq!(escape_controls("\u{85}"), "\\u0085");
        assert_eq!(escape_controls("\u{9f}"), "\\u009f");
        assert_eq!(escape_controls("a\u{0}b\u{1f}c"), "a\\u0000b\\u001fc");

        let escaped = escape_controls("quote \" and control \u{7f}");
        assert!(escaped.contains("\\u007f"));
        assert!(!escaped.chars().any(char::is_control));
    }

    #[test]
    fn bounded_scope_accepts_empty_and_the_exact_byte_bound() {
        assert_eq!(
            bounded_scope("").expect("empty scope is allowed").as_str(),
            ""
        );

        let exact = "s".repeat(MAX_SCOPE_BYTES);
        assert_eq!(
            bounded_scope(&exact)
                .expect("exact bound accepted")
                .as_str(),
            exact
        );

        // The refusal diagnostic is static: the rejected text is neither echoed
        // nor truncated into it. The over-bound input therefore carries a
        // sentinel prefix that any echo, whole or truncated, would reveal.
        let sentinel = "scope-echo-sentinel";
        let over = format!(
            "{sentinel}{}",
            "s".repeat(MAX_SCOPE_BYTES + 1 - sentinel.len())
        );
        assert_eq!(over.len(), MAX_SCOPE_BYTES + 1);
        let error = bounded_scope(&over).expect_err("one over the bound is refused");
        assert_eq!(error.category(), ErrorCategory::ResourceLimit);
        assert_eq!(error.retry(), RetryGuidance::DoNotRetry);
        assert_eq!(error.message(), "tool resource scope exceeds its bound");
        assert!(
            !error.message().contains(sentinel),
            "static diagnostic must not echo or truncate the rejected scope"
        );
    }

    #[test]
    fn parse_object_args_returns_the_strict_map_and_keeps_parser_diagnostics() {
        let good = call("host_read", M0_REVISION, r#"{ "path" : "src" }"#);
        let map = parse_object_args(&good).expect("object-root arguments parse");
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("path"), Some(&text("src")));

        let malformed = call("host_read", M0_REVISION, r#"{oops}"#);
        assert_invalid(
            parse_object_args(&malformed),
            "arguments are not valid JSON",
        );

        let duplicate = call("host_read", M0_REVISION, r#"{"path":"src","path":"dst"}"#);
        assert_invalid(
            parse_object_args(&duplicate),
            "arguments contain a duplicate object key",
        );

        let mut nested = String::new();
        for _ in 0..=MAX_ARGS_DEPTH {
            nested.push('[');
        }
        for _ in 0..=MAX_ARGS_DEPTH {
            nested.push(']');
        }
        let deep = call("host_read", M0_REVISION, &format!(r#"{{"a":{nested}}}"#));
        let error = parse_object_args(&deep).expect_err("depth exhaustion is refused");
        assert_eq!(error.category(), ErrorCategory::ResourceLimit);
        assert_eq!(error.retry(), RetryGuidance::DoNotRetry);
        assert_eq!(error.message(), "argument depth budget exhausted");

        let items = vec!["0"; MAX_ARGS_NODES].join(",");
        let wide = call("host_read", M0_REVISION, &format!(r#"{{"a":[{items}]}}"#));
        let error = parse_object_args(&wide).expect_err("node exhaustion is refused");
        assert_eq!(error.category(), ErrorCategory::ResourceLimit);
        assert_eq!(error.message(), "argument node budget exhausted");
    }

    #[test]
    fn is_auto_read_tool_accepts_exactly_the_m0_names() {
        assert!(is_auto_read_tool("host_read"));
        assert!(is_auto_read_tool("host_search"));
        assert!(is_auto_read_tool("host_archive"));
        for name in [
            "host_write",
            "host_exec",
            "host_delete",
            "HOST_READ",
            "Host_Search",
            "host-read",
            "host_search2",
            "host_read ",
            "",
            "host",
        ] {
            assert!(!is_auto_read_tool(name), "{name:?}");
        }
    }
}
