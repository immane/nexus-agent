//! Runtime-authorized argv execution behind mandatory OS sandbox backends.

use std::io::{Read, Result as IoResult, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::plugins::PluginGrant;
use nexus_core::{
    EffectState, ErrorCategory, Evidence, ExecutionStatus, M0_REVISION, RetryGuidance, ToolCall,
    ToolContext, ToolId, ToolOutcome, ToolPort, ToolSpec,
};

pub(crate) mod session;

pub const HOST_EXEC_TOOL: &str = "host_exec";
const OUTPUT_LIMIT: usize = 65_536;
const CLEANUP_GRACE: Duration = Duration::from_millis(250);
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const DRAIN_QUANTUM: usize = 64 * 1024;
const MAX_PROBE_OWNERS: usize = 4;
static PROBE_OWNERS: AtomicUsize = AtomicUsize::new(0);
const EXEC_SCHEMA: &str = r#"{"type":"object","properties":{"argv":{"type":"array","items":{"type":"string","minLength":1},"minItems":1}},"required":["argv"],"additionalProperties":false}"#;
const DEVELOPMENT_EXEC_SCHEMA: &str = r#"{"type":"object","properties":{"argv":{"type":"array","items":{"type":"string","minLength":1},"minItems":1},"write_dir":{"type":"string","minLength":1}},"required":["argv"],"additionalProperties":false}"#;

fn exec_spec(development: bool, network_access: bool) -> ToolSpec {
    let network = if network_access {
        "enabled with host reachability"
    } else {
        "disabled"
    };
    let permissions = if development {
        "Project and temporary writes are automatic; declare write_dir for an approved external directory. Other files are broadly readable except protected paths."
    } else {
        "Project read/write. Requires approval."
    };
    ToolSpec::new(
        ToolId::new(HOST_EXEC_TOOL, M0_REVISION).expect("static tool id"),
        format!("Run argv without a shell in a mandatory OS filesystem sandbox. Network {network}. {permissions}"),
        if development { DEVELOPMENT_EXEC_SCHEMA } else { EXEC_SCHEMA },
    ).expect("static exec description")
}

/// Sandboxed executor used by the real-tools composition roots.
pub struct SandboxedExecutor {
    root: PathBuf,
    backend: Backend,
    probe: OnceLock<Result<(), SandboxFailure>>,
    spec: ToolSpec,
    development: Option<nexus_permissions::DirectoryPolicy>,
    path: std::ffi::OsString,
    network_access: bool,
    plugin_read_dir: Option<PathBuf>,
}

#[derive(Clone)]
enum Backend {
    #[cfg(target_os = "macos")]
    MacOs(PathBuf),
    #[cfg(target_os = "linux")]
    Linux(PathBuf),
    Unavailable(SandboxFailure),
}

#[derive(Clone, Copy)]
enum SandboxFailure {
    Missing,
    LaunchFailed,
    ProbeFailed,
}

impl SandboxFailure {
    fn message(self) -> &'static str {
        match self {
            Self::Missing => "required exec sandbox program was not found",
            Self::LaunchFailed => "exec sandbox program was found but could not be started",
            Self::ProbeFailed => {
                "exec sandbox program was found but its initialization probe failed"
            }
        }
    }
}

impl SandboxedExecutor {
    pub fn with_root(root: &Path) -> Result<Self, nexus_core::AgentError> {
        Self::unprobed(root)
    }

    fn unprobed(root: &Path) -> Result<Self, nexus_core::AgentError> {
        let root = std::fs::canonicalize(root)
            .map_err(|_| error(ErrorCategory::InvalidInput, "exec root is invalid"))?;
        if !root.is_dir() {
            return Err(error(ErrorCategory::InvalidInput, "exec root is invalid"));
        }
        let backend = find_backend();
        let spec = exec_spec(false, true);
        Ok(Self {
            root,
            backend,
            probe: OnceLock::new(),
            spec,
            development: None,
            network_access: true,
            plugin_read_dir: None,
            path: "/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin".into(),
        })
    }

    /// Resolve an operator-selected macOS plugin dependency directory.
    pub fn plugin_read_directory(path: &Path) -> Result<PathBuf, nexus_core::AgentError> {
        let invalid = || {
            error(
                ErrorCategory::InvalidInput,
                "invalid plugin read-only directory",
            )
        };
        if !cfg!(target_os = "macos") || !path.is_absolute() {
            return Err(invalid());
        }
        let path = path.canonicalize().map_err(|_| invalid())?;
        let home = std::env::var_os("HOME")
            .and_then(|home| PathBuf::from(home).canonicalize().ok())
            .ok_or_else(invalid)?;
        let policy = nexus_permissions::DirectoryPolicy::new(&home).map_err(|_| invalid())?;
        let overlaps = |other: &Path| other.starts_with(&path) || path.starts_with(other);
        if path.components().count() < 3
            || !path.is_dir()
            || home.starts_with(&path)
            || overlaps(&home.join(".config"))
            || overlaps(&home.join("Library/Application Support/Nexus Agent"))
            || overlaps(&home.join("Library/Application Support/Google/Chrome"))
            || policy.protected().iter().any(|other| overlaps(other))
            || path.to_str().is_none_or(|text| {
                text.len() > 1024 || text.chars().any(|c| {
                    c.is_control() || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                })
            })
        {
            return Err(invalid());
        }
        Ok(path)
    }

    /// Bind the stored, canonical grant to this plugin-only executor.
    pub fn with_plugin_read_directory(
        mut self,
        path: &Path,
    ) -> Result<Self, nexus_core::AgentError> {
        if Self::plugin_read_directory(path)? != path {
            return Err(error(
                ErrorCategory::InvalidInput,
                "plugin read-only directory has changed",
            ));
        }
        self.plugin_read_dir = Some(path.to_owned());
        Ok(self)
    }

    pub(crate) fn plugin_read_grant(&self) -> Option<&Path> {
        self.plugin_read_dir.as_deref()
    }

    /// Development execution keeps the host PATH but never inherits secrets.
    /// Reads are broad with protected paths; writes stay bounded by the OS.
    pub fn development(root: &Path) -> Result<Self, nexus_core::AgentError> {
        let mut executor = Self::unprobed(root)?;
        executor.development = Some(
            nexus_permissions::DirectoryPolicy::new(root)
                .map_err(|_| error(ErrorCategory::InvalidInput, "permissions root is invalid"))?,
        );
        executor.path = std::env::var_os("PATH").unwrap_or_else(|| executor.path.clone());
        executor.spec = exec_spec(true, true);
        Ok(executor)
    }

    /// Binds the operator's network policy before the first sandbox probe.
    pub fn with_network_access(mut self, enabled: bool) -> Self {
        self.network_access = enabled;
        self.probe = OnceLock::new();
        self.spec = exec_spec(self.development.is_some(), enabled);
        self
    }

    // Verify only the selected profile. No fallback to another mode or to
    // unsandboxed execution if isolation fails.
    fn probe(&self) -> Result<(), SandboxFailure> {
        if let Backend::Unavailable(reason) = self.backend {
            return Err(reason);
        }
        self.probe
            .get_or_init(|| {
                let Some(probe_slot) = ProbeSlot::acquire() else {
                    return Err(SandboxFailure::ProbeFailed);
                };
                let mut probe_slot = Some(probe_slot);
                let mut probe = self.command(&["/usr/bin/true"], None, None);
                #[cfg(unix)]
                {
                    use std::os::unix::process::CommandExt;
                    probe.process_group(0);
                }
                self.configure_environment(&mut probe);
                match probe
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    Ok(mut child) => {
                        let deadline = Instant::now() + PROBE_TIMEOUT;
                        loop {
                            match child.try_wait() {
                                Ok(Some(status)) if status.success() => {
                                    drop(probe_slot.take());
                                    return Ok(());
                                }
                                Ok(Some(_)) => {
                                    drop(probe_slot.take());
                                    return Err(SandboxFailure::ProbeFailed);
                                }
                                Err(_) => {
                                    terminate_process_group(&mut child);
                                    let slot = probe_slot.take().expect("probe slot is owned");
                                    thread::spawn(move || {
                                        let _slot = slot;
                                        retain_probe_child_until_reaped(child);
                                    });
                                    return Err(SandboxFailure::ProbeFailed);
                                }
                                Ok(None) if Instant::now() < deadline => {
                                    thread::sleep(Duration::from_millis(10))
                                }
                                Ok(None) => {
                                    terminate_process_group(&mut child);
                                    if wait_bounded(&mut child, CLEANUP_GRACE).is_none() {
                                        let slot = probe_slot.take().expect("probe slot is owned");
                                        thread::spawn(move || {
                                            let _slot = slot;
                                            retain_probe_child_until_reaped(child);
                                        });
                                    } else {
                                        drop(probe_slot.take());
                                    }
                                    return Err(SandboxFailure::ProbeFailed);
                                }
                            }
                        }
                    }
                    Err(_) => {
                        drop(probe_slot.take());
                        Err(SandboxFailure::LaunchFailed)
                    }
                }
            })
            .as_ref()
            .map(|_| ())
            .map_err(|reason| *reason)
    }

    fn configure_environment(&self, command: &mut Command) {
        configure_environment(command, &self.root);
        command.env("PATH", &self.path);
        if let Some(policy) = &self.development {
            if let Some(temporary) = policy.temporary().last() {
                command.env("TMPDIR", temporary);
            }
            command.env("PYTHONDONTWRITEBYTECODE", "1");
        }
    }

    /// Checks sandbox availability, running the initialization probe on first use.
    #[must_use]
    pub fn sandbox_available(&self) -> bool {
        self.probe().is_ok()
    }

    fn run(&self, call: &ToolCall, context: &ToolContext) -> Result<(String, bool), Failure> {
        if let Backend::Unavailable(reason) = self.backend {
            return Err(Failure::Unavailable(reason));
        }
        context.check_active().map_err(|_| {
            if context.is_cancelled() {
                Failure::Cancelled
            } else {
                Failure::TimedOut
            }
        })?;
        let args: serde_json::Value =
            serde_json::from_str(call.args().as_str()).map_err(|_| Failure::Invalid)?;
        if !args.as_object().is_some_and(|object| {
            object.contains_key("argv")
                && object
                    .keys()
                    .all(|key| key == "argv" || self.development.is_some() && key == "write_dir")
        }) {
            return Err(Failure::Invalid);
        }
        let argv = args
            .get("argv")
            .and_then(serde_json::Value::as_array)
            .filter(|v| !v.is_empty())
            .ok_or(Failure::Invalid)?;
        let mut strings = Vec::with_capacity(argv.len());
        for arg in argv {
            let value = arg
                .as_str()
                .filter(|s| !s.is_empty() && !s.contains('\0'))
                .ok_or(Failure::Invalid)?;
            strings.push(value);
        }

        let write_dir = if let Some(value) = args.get("write_dir") {
            let policy = self.development.as_ref().ok_or(Failure::Invalid)?;
            let path = policy
                .resolve(value.as_str().ok_or(Failure::Invalid)?)
                .map_err(|_| Failure::Permission)?;
            if !path.is_dir()
                || !nexus_permissions::exec_directory_scope_matches(context.scope().as_str(), &path)
            {
                return Err(Failure::Permission);
            }
            Some(path)
        } else {
            if self.development.is_some()
                && !nexus_permissions::exec_workspace_scope_matches(context.scope().as_str())
            {
                return Err(Failure::Permission);
            }
            None
        };
        self.run_argv(&strings, write_dir.as_deref(), None, context, None)
    }

    fn check_grant(&self, plugin: bool) -> Result<(), Failure> {
        if let Some(path) = &self.plugin_read_dir
            && (!plugin || path.canonicalize().as_deref().ok() != Some(path) || !path.is_dir())
        {
            return Err(Failure::Permission);
        }
        Ok(())
    }

    fn prepare_command(
        &self,
        argv: &[&str],
        write_dir: Option<&Path>,
        mode: CommandMode,
    ) -> Result<PreparedCommand, Failure> {
        #[cfg(target_os = "macos")]
        let scratch = match mode {
            CommandMode::Exec => None,
            CommandMode::Plugin => Some(PluginScratch::new().map_err(|_| Failure::Scratch)?),
            CommandMode::Session => Some(PluginScratch::session().map_err(|_| Failure::Scratch)?),
        };
        #[cfg(target_os = "macos")]
        let temp = scratch.as_ref().map(|scratch| scratch.0.as_path());
        #[cfg(target_os = "linux")]
        let temp = (!matches!(mode, CommandMode::Exec)).then(|| {
            Path::new(if self.root.starts_with("/tmp") {
                "/run/nexus-plugin-tmp"
            } else {
                "/tmp"
            })
        });
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let temp = None;
        let mut command = self.command(argv, write_dir, temp);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        self.configure_environment(&mut command);
        if let Some(temp) = temp {
            command.env("TMPDIR", temp);
            // Programs expect a writable home for per-user caches and profiles.
            // Use a private home instead of the host home.
            let home = temp.join("home");
            // On Linux the session's path exists only after bwrap mounts it.
            if cfg!(target_os = "macos") || matches!(mode, CommandMode::Plugin) {
                let _ = std::fs::create_dir_all(&home);
            }
            command.env("HOME", home);
        }
        Ok(PreparedCommand {
            command,
            #[cfg(target_os = "macos")]
            _scratch: scratch,
        })
    }

    fn run_argv(
        &self,
        argv: &[&str],
        write_dir: Option<&Path>,
        input: Option<&[u8]>,
        context: &ToolContext,
        grant: Option<&PluginGrant>,
    ) -> Result<(String, bool), Failure> {
        let plugin = grant.is_some();
        self.check_grant(plugin)?;
        self.probe().map_err(Failure::Unavailable)?;
        check_active(context)?;
        let PreparedCommand {
            mut command,
            #[cfg(target_os = "macos")]
            _scratch,
        } = self.prepare_command(
            argv,
            write_dir,
            if plugin {
                CommandMode::Plugin
            } else {
                CommandMode::Exec
            },
        )?;
        command
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Path resolution may block; re-check immediately before spawning.
        let mut spawn = || {
            check_active(context)?;
            command.spawn().map_err(|_| Failure::Spawn)
        };
        let mut child = match grant {
            Some(grant) => grant.while_enabled(spawn).ok_or(Failure::Disabled)??,
            None => spawn()?,
        };
        let mut stdin = child.stdin.take();
        let mut remaining = input.unwrap_or_default();
        let mut stdout = child.stdout.take().expect("piped stdout");
        let mut stderr = child.stderr.take().expect("piped stderr");
        if !both_pipes_nonblocking(set_nonblocking(&stdout), set_nonblocking(&stderr)) {
            abort_unreadable_pipes(&mut child, stdout, stderr);
            return Err(Failure::Output);
        }
        if stdin
            .as_ref()
            .is_some_and(|pipe| set_nonblocking(pipe).is_err())
        {
            drop(stdin.take());
            abort_unreadable_pipes(&mut child, stdout, stderr);
            return Err(Failure::Input);
        }
        let mut out = CapturedOutput::new(OUTPUT_LIMIT);
        let mut err = CapturedOutput::new(OUTPUT_LIMIT);
        let mut status = None;
        let mut cleanup_deadline = None;
        let mut interruption = None;
        loop {
            if interruption.is_none() && context.check_active().is_err() {
                interruption = Some(if context.is_cancelled() {
                    Failure::Cancelled
                } else {
                    Failure::TimedOut
                });
                drop(stdin.take());
                terminate_process_group(&mut child);
            }
            if status.is_none() {
                status = match child.try_wait() {
                    Ok(status) => status,
                    Err(_) => {
                        drop(stdin.take());
                        terminate_process_group(&mut child);
                        retain_child_until_reaped(&mut child, &mut stdout, &mut stderr);
                        return Err(Failure::Wait);
                    }
                };
                if status.is_some() {
                    drop(stdin.take());
                    // Stop remaining members of the original group as soon as the
                    // direct leader exits; pipe closure alone cannot establish that
                    // a descendant has stopped executing.
                    terminate_process_group(&mut child);
                    cleanup_deadline = Some(Instant::now() + CLEANUP_GRACE);
                }
            }
            if let Some(pipe) = stdin.as_mut() {
                match pipe.write(remaining) {
                    Ok(0) if !remaining.is_empty() => {
                        interruption = Some(Failure::Input);
                        drop(stdin.take());
                        terminate_process_group(&mut child);
                    }
                    Ok(n) => {
                        remaining = &remaining[n..];
                        if remaining.is_empty() {
                            drop(stdin.take());
                        }
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                        ) => {}
                    Err(_) => {
                        interruption = Some(Failure::Input);
                        drop(stdin.take());
                        terminate_process_group(&mut child);
                    }
                }
            }
            if drain_pipe(&mut stdout, &mut out).is_err()
                || drain_pipe(&mut stderr, &mut err).is_err()
            {
                drop(stdin.take());
                terminate_process_group(&mut child);
                retain_child_until_reaped(&mut child, &mut stdout, &mut stderr);
                return Err(Failure::Output);
            }
            if status.is_some() && out.eof && err.eof {
                break;
            }
            if cleanup_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                // A descendant may have escaped the process group while keeping a
                // pipe open. Keep this tool worker alive (and quarantinable) until
                // the inherited descriptors close; do not abandon pipe ownership.
                while !out.eof || !err.eof {
                    if drain_pipe(&mut stdout, &mut out).is_err()
                        || drain_pipe(&mut stderr, &mut err).is_err()
                    {
                        // A read error is not EOF and does not prove that a
                        // descendant released the pipe. Retain ownership
                        // through the common cleanup path until both pipes
                        // close; the runtime may quarantine this worker.
                        retain_child_until_reaped(&mut child, &mut stdout, &mut stderr);
                        return Err(Failure::Output);
                    }
                    if !out.eof || !err.eof {
                        thread::sleep(Duration::from_millis(10));
                    }
                }
                break;
            }
            let timeout = rustix::event::Timespec {
                tv_sec: 0,
                tv_nsec: 10_000_000,
            };
            let mut fds = Vec::with_capacity(2 + usize::from(stdin.is_some()));
            if let Some(pipe) = &stdin {
                fds.push(rustix::event::PollFd::new(
                    pipe,
                    rustix::event::PollFlags::OUT,
                ));
            }
            if !out.eof {
                fds.push(rustix::event::PollFd::new(
                    &stdout,
                    rustix::event::PollFlags::IN,
                ));
            }
            if !err.eof {
                fds.push(rustix::event::PollFd::new(
                    &stderr,
                    rustix::event::PollFlags::IN,
                ));
            }
            if fds.is_empty() {
                thread::sleep(Duration::from_millis(10));
            } else if let Err(error) = rustix::event::poll(&mut fds, Some(&timeout))
                && error != rustix::io::Errno::INTR
            {
                drop(fds);
                drop(stdin.take());
                terminate_process_group(&mut child);
                retain_child_until_reaped(&mut child, &mut stdout, &mut stderr);
                return Err(Failure::Output);
            }
        }
        let status = status.ok_or(Failure::Wait)?;
        if let Some(interruption) = interruption {
            return Err(interruption);
        }
        if !remaining.is_empty() {
            return Err(Failure::Input);
        }
        if !out.eof || !err.eof {
            return Err(Failure::Output);
        }
        let mut text = String::from_utf8_lossy(&out.bytes).into_owned();
        if !err.bytes.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&String::from_utf8_lossy(&err.bytes));
        }
        let mut truncated = out.truncated || err.truncated || !out.eof || !err.eof;
        if text.len() > context.output_budget_bytes() {
            let mut end = context.output_budget_bytes();
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            truncated = true;
        }
        if truncated {
            text.push_str("\n[output truncated]");
        }
        if status.success() {
            Ok((text, truncated))
        } else {
            Err(Failure::Exit(text, truncated))
        }
    }

    fn command(&self, argv: &[&str], write_dir: Option<&Path>, temp: Option<&Path>) -> Command {
        match &self.backend {
            #[cfg(target_os = "macos")]
            Backend::MacOs(sandbox) => {
                let mut profile = self.development.as_ref().map_or_else(
                    || mac_profile(&self.root),
                    |policy| mac_development_profile(policy, write_dir),
                );
                if self.network_access {
                    // DNS uses the system resolver service; filesystem authority
                    // remains defined by the selected profile above.
                    // The Darwin resolver inspects the /var symlink itself.
                    // Its metadata is sufficient; do not grant the subtree.
                    profile.push_str("(allow network-outbound)\n(allow system-socket)\n(allow file-read-metadata (literal \"/var\"))\n");
                    profile.push_str("(allow file-read* (subpath \"/private/etc/ssl\"))\n(allow file-read* (literal \"/private/etc/hosts\") (literal \"/private/etc/resolv.conf\") (literal \"/private/var/run/resolv.conf\") (literal \"/private/etc/services\") (literal \"/private/etc/protocols\") (literal \"/private/var/select/sh\"))\n");
                }
                if let Some(temp) = temp {
                    use std::fmt::Write as _;
                    for parent in temp.ancestors().skip(1) {
                        writeln!(
                            profile,
                            "(allow file-read-metadata (literal \"{}\"))",
                            sbpl_quote(parent.to_str().expect("canonical UTF-8 scratch path"))
                        )
                        .unwrap();
                    }
                    writeln!(
                        profile,
                        "(allow file-read* file-write* (subpath \"{}\"))",
                        sbpl_quote(temp.to_str().expect("canonical UTF-8 scratch path"))
                    )
                    .unwrap();
                    // A private filesystem socket is local IPC, not permission
                    // to bind TCP ports or access other services' sockets.
                    writeln!(
                        profile,
                        "(allow network-bind (local unix-socket (subpath \"{}\")))",
                        sbpl_quote(temp.to_str().expect("canonical UTF-8 scratch path"))
                    )
                    .unwrap();
                    if let Some(dir) = &self.plugin_read_dir {
                        for parent in dir.ancestors().skip(1) {
                            writeln!(
                                profile,
                                "(allow file-read-metadata (literal \"{}\"))",
                                sbpl_quote(parent.to_str().expect("canonical UTF-8 grant path"))
                            )
                            .unwrap();
                        }
                        let path = sbpl_quote(dir.to_str().expect("canonical UTF-8 grant path"));
                        writeln!(profile,
                            "(allow file-read* (subpath \"{path}\"))\n(deny file-write* (subpath \"{path}\"))").unwrap();
                        // Native runtimes register private Mach rendezvous
                        // services. This grant is user-authorized per plugin and
                        // does not relax filesystem or network authority.
                        profile.push_str("(allow mach-register)\n");
                    }
                }
                // A broad development profile or dependency grant must not
                // expose another session's browser profile.
                profile.push_str("(deny file-read* file-write* (regex #\"^/private/var/tmp/nexus-mcp-[0-9]+-[0-9]+(/|$)\"))\n");
                if let Some(temp) = temp.filter(|path| path.starts_with("/private/var/tmp")) {
                    use std::fmt::Write as _;
                    let path = sbpl_quote(temp.to_str().expect("canonical UTF-8 scratch path"));
                    writeln!(
                        profile,
                        "(allow file-read* file-write* (subpath \"{path}\"))"
                    )
                    .unwrap();
                }
                let mut command = Command::new(sandbox);
                command.arg("-p").arg(profile).arg("--").args(argv);
                command
            }
            #[cfg(target_os = "linux")]
            Backend::Linux(bwrap) => {
                let mut command = Command::new(bwrap);
                if self.development.is_some() {
                    command.args(["--ro-bind", "/", "/"]);
                }
                command.args([
                    "--die-with-parent",
                    "--new-session",
                    "--unshare-all",
                    "--proc",
                    "/proc",
                    "--dev",
                    "/dev",
                ]);
                if self.network_access {
                    command.arg("--share-net");
                }
                for path in ["/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc"] {
                    if self.development.is_none() && Path::new(path).exists() {
                        command.args(["--ro-bind", path, path]);
                    }
                }
                if self.network_access
                    && self.development.is_none()
                    && let Ok(resolver) = std::fs::canonicalize("/etc/resolv.conf")
                    && !resolver.starts_with("/etc")
                {
                    // systemd commonly symlinks resolv.conf into /run. Expose
                    // only that resolver file, not all runtime state/sockets.
                    command.arg("--ro-bind").arg(&resolver).arg(&resolver);
                }
                if let Some(policy) = &self.development {
                    for path in policy
                        .temporary()
                        .iter()
                        .map(PathBuf::as_path)
                        .chain(write_dir)
                    {
                        command.arg("--bind").arg(path).arg(path);
                    }
                }
                if let Some(temp) = temp {
                    command.arg("--tmpfs").arg(temp);
                }
                let mut parents: Vec<_> = self.root.ancestors().collect();
                parents.reverse();
                for parent in parents
                    .into_iter()
                    .skip(1)
                    .take_while(|path| *path != self.root)
                {
                    if self.development.is_none() {
                        command.args(["--dir"]).arg(parent);
                    }
                }
                command.args(["--bind"]).arg(&self.root).arg(&self.root);
                // Masks must follow every writable bind, or a later project/
                // directory mount could expose credentials again.
                if let Some(policy) = &self.development {
                    for path in policy.protected() {
                        if path.is_dir() {
                            command
                                .arg("--tmpfs")
                                .arg(path)
                                .arg("--remount-ro")
                                .arg(path);
                        } else if path.is_file() {
                            command.arg("--ro-bind").arg("/dev/null").arg(path);
                        }
                    }
                }
                command
                    .args(["--chdir"])
                    .arg(&self.root)
                    .args(["--", argv[0]])
                    .args(&argv[1..]);
                command
            }
            Backend::Unavailable(_) => unreachable!("unavailable sandboxes never build commands"),
        }
    }
}

enum CommandMode {
    Exec,
    Plugin,
    Session,
}

struct PreparedCommand {
    command: Command,
    // Must outlive the process and pipe cleanup.
    #[cfg(target_os = "macos")]
    _scratch: Option<PluginScratch>,
}

fn check_active(context: &ToolContext) -> Result<(), Failure> {
    context.check_active().map_err(|_| {
        if context.is_cancelled() {
            Failure::Cancelled
        } else {
            Failure::TimedOut
        }
    })
}

#[cfg(target_os = "macos")]
pub(crate) struct PluginScratch(pub(crate) PathBuf);

#[cfg(target_os = "macos")]
impl PluginScratch {
    pub(crate) fn new() -> IoResult<Self> {
        let base = std::fs::canonicalize("/private/tmp")
            .or_else(|_| std::fs::canonicalize(std::env::temp_dir()))?;
        Self::create(base, "nexus-plugin")
    }

    fn session() -> IoResult<Self> {
        // Keep browser profiles outside the general tool temp roots and Unix
        // socket paths short enough for Chromium.
        Self::create(std::fs::canonicalize("/private/var/tmp")?, "nexus-mcp")
    }

    fn create(base: PathBuf, prefix: &str) -> IoResult<Self> {
        use std::os::unix::fs::DirBuilderExt;
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        if base.to_str().is_none() {
            return Err(std::io::Error::other("plugin temp directory is not UTF-8"));
        }
        for _ in 0..32 {
            let path = base.join(format!(
                "{prefix}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(std::io::Error::other(
            "cannot allocate a unique plugin temp directory",
        ))
    }
}

#[cfg(target_os = "macos")]
impl Drop for PluginScratch {
    fn drop(&mut self) {
        // Never follow links planted by the plugin while cleaning the tree.
        if let Err(error) = std::fs::remove_dir_all(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("nexus-tools: failed to clean plugin temporary directory");
        }
    }
}

fn configure_environment(command: &mut Command, root: &Path) {
    command
        .current_dir(root)
        .env_clear()
        .env(
            "PATH",
            "/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin",
        )
        .env("HOME", "/nonexistent");
}

struct CapturedOutput {
    bytes: Vec<u8>,
    limit: usize,
    truncated: bool,
    eof: bool,
}

impl CapturedOutput {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(limit.min(8192)),
            limit,
            truncated: false,
            eof: false,
        }
    }
}

#[cfg(unix)]
fn set_nonblocking(file: &impl std::os::fd::AsFd) -> rustix::io::Result<()> {
    use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
    let flags = fcntl_getfl(file)?;
    fcntl_setfl(file, flags | OFlags::NONBLOCK)
}

#[cfg(not(unix))]
fn set_nonblocking(_: &impl std::os::fd::AsFd) -> IoResult<()> {
    Ok(())
}

fn drain_pipe(reader: &mut impl Read, output: &mut CapturedOutput) -> IoResult<()> {
    let mut buffer = [0_u8; 8192];
    let mut drained = 0;
    while drained < DRAIN_QUANTUM {
        match reader.read(&mut buffer) {
            Ok(0) => {
                output.eof = true;
                return Ok(());
            }
            Ok(count) => {
                drained += count;
                let remaining = output.limit.saturating_sub(output.bytes.len());
                let retain = remaining.min(count);
                output.bytes.extend_from_slice(&buffer[..retain]);
                output.truncated |= retain < count;
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
            // Let the owner re-check cancellation/deadlines instead of
            // retrying indefinitely inside one drain quantum.
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => return Ok(()),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn both_pipes_nonblocking<E1, E2>(stdout: Result<(), E1>, stderr: Result<(), E2>) -> bool {
    stdout.is_ok() && stderr.is_ok()
}

fn wait_result_reaped<T, E>(result: Result<Option<T>, E>) -> bool {
    matches!(result, Ok(Some(_)))
}

fn wait_bounded(
    child: &mut std::process::Child,
    grace: Duration,
) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            _ => return None,
        }
    }
}

fn retain_child_until_reaped(
    child: &mut std::process::Child,
    stdout: &mut impl Read,
    stderr: &mut impl Read,
) {
    loop {
        let mut out = CapturedOutput::new(0);
        let mut err = CapturedOutput::new(0);
        let _ = drain_pipe(stdout, &mut out);
        let _ = drain_pipe(stderr, &mut err);
        if cleanup_complete(wait_result_reaped(child.try_wait()), out.eof, err.eof) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn retain_process_until_reaped(child: &mut std::process::Child) {
    loop {
        if wait_result_reaped(child.try_wait()) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn abort_unreadable_pipes(child: &mut std::process::Child, stdout: impl Read, stderr: impl Read) {
    terminate_process_group(child);
    // Never read a descriptor whose nonblocking setup failed: it may block
    // forever while a descendant owns its write end. Closing our read ends
    // makes writers observe a closed pipe; keep direct-child ownership until
    // it is reaped so the runtime can quarantine this worker if necessary.
    drop(stdout);
    drop(stderr);
    retain_process_until_reaped(child);
}

fn cleanup_complete(child_exited: bool, stdout_eof: bool, stderr_eof: bool) -> bool {
    child_exited && stdout_eof && stderr_eof
}

fn retain_probe_child_until_reaped(mut child: std::process::Child) {
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            _ => thread::sleep(Duration::from_millis(10)),
        }
    }
}

struct ProbeSlot;

impl ProbeSlot {
    fn acquire() -> Option<Self> {
        PROBE_OWNERS
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < MAX_PROBE_OWNERS).then_some(count + 1)
            })
            .ok()
            .map(|_| Self)
    }
}

impl Drop for ProbeSlot {
    fn drop(&mut self) {
        PROBE_OWNERS.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(target_os = "macos")]
fn mac_profile(root: &Path) -> String {
    let root = sbpl_quote(&root.to_string_lossy());
    // macOS process startup needs access to the root directory itself.
    // A literal grants only that directory, not its children (subpath "/").
    format!(
        "(version 1)\n(deny default)\n(allow process*)\n(allow sysctl-read)\n(allow mach-lookup)\n(allow file-read* (literal \"/\"))\n(allow file-read-metadata (literal \"/opt\"))\n(allow file-read* (subpath \"/System\"))\n(allow file-read* (subpath \"/usr\"))\n(allow file-read* (subpath \"/bin\"))\n(allow file-read* (subpath \"/sbin\"))\n(allow file-read* (subpath \"/Library\"))\n(allow file-read* (subpath \"/opt/homebrew\"))\n(allow file-read* (subpath \"/usr/local\"))\n(allow file-read* (subpath \"/private/var/db\"))\n(allow file-read* (subpath \"/private/tmp\"))\n(allow file-read* (subpath \"/dev\"))\n(allow file-read* (subpath \"{root}\"))\n(allow file-write* (subpath \"{root}\"))\n"
    )
}

#[cfg(target_os = "macos")]
fn mac_development_profile(
    policy: &nexus_permissions::DirectoryPolicy,
    write_dir: Option<&Path>,
) -> String {
    let mut profile = "(version 1)\n(deny default)\n(allow process*)\n(allow sysctl-read)\n(allow mach-lookup)\n(allow file-read*)\n".to_owned();
    for path in std::iter::once(policy.root())
        .chain(policy.temporary().iter().map(PathBuf::as_path))
        .chain(write_dir)
    {
        profile.push_str(&format!(
            "(allow file-write* (subpath \"{}\"))\n",
            sbpl_quote(&path.to_string_lossy())
        ));
    }
    profile.push_str("(allow file-write* (literal \"/dev/null\"))\n");
    for path in policy.protected() {
        profile.push_str(&format!(
            "(deny file-read* file-write* (subpath \"{}\"))\n",
            sbpl_quote(&path.to_string_lossy())
        ));
    }
    profile
}

#[cfg(target_os = "macos")]
fn sbpl_quote(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

#[cfg(unix)]
fn terminate_process_group(child: &mut std::process::Child) {
    let group = rustix::process::Pid::from_child(child);
    let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    let _ = child.kill();
}

#[cfg(not(unix))]
fn terminate_process_group(child: &mut std::process::Child) {
    let _ = child.kill();
}

fn find_backend() -> Backend {
    #[cfg(target_os = "macos")]
    if Path::new("/usr/bin/sandbox-exec").is_file() {
        return Backend::MacOs(PathBuf::from("/usr/bin/sandbox-exec"));
    }
    #[cfg(target_os = "macos")]
    let (name, make) = ("sandbox-exec", Backend::MacOs as fn(PathBuf) -> Backend);
    #[cfg(target_os = "linux")]
    let (name, make) = ("bwrap", Backend::Linux as fn(PathBuf) -> Backend);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    return Backend::Unavailable(SandboxFailure::Missing);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let Some(binary) = std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
        else {
            return Backend::Unavailable(SandboxFailure::Missing);
        };
        make(binary)
    }
}

enum Failure {
    Disabled,
    Permission,
    Unavailable(SandboxFailure),
    Invalid,
    Spawn,
    #[cfg(target_os = "macos")]
    Scratch,
    Wait,
    Output,
    Input,
    Cancelled,
    TimedOut,
    Exit(String, bool),
    SessionBusy,
    SessionLost,
    SessionRevoked,
    SessionClosed(String),
}
fn error(category: ErrorCategory, message: &'static str) -> nexus_core::AgentError {
    nexus_core::AgentError::new(category, message, RetryGuidance::DoNotRetry).expect("static error")
}

impl ToolPort for SandboxedExecutor {
    fn describe(&self) -> ToolSpec {
        self.spec.clone()
    }
    fn execute(&self, call: &ToolCall, context: &ToolContext) -> ToolOutcome {
        Self::outcome(self.run(call, context), context)
    }
}

impl SandboxedExecutor {
    pub(crate) fn execute_argv(
        &self,
        argv: &[&str],
        input: Option<&[u8]>,
        context: &ToolContext,
        grant: &PluginGrant,
    ) -> ToolOutcome {
        debug_assert!(self.development.is_none());
        Self::outcome(
            if grant.is_enabled() {
                self.run_argv(argv, None, input, context, Some(grant))
            } else {
                Err(Failure::Disabled)
            },
            context,
        )
    }

    fn outcome(result: Result<(String, bool), Failure>, context: &ToolContext) -> ToolOutcome {
        let (status, effect, evidence, content, truncated) = match result {
            Err(Failure::SessionBusy) => (
                ExecutionStatus::Denied,
                EffectState::NotStarted,
                Evidence::HostObserved,
                "command plugin session is busy or at capacity".to_owned(),
                false,
            ),
            Err(Failure::SessionLost) => (
                ExecutionStatus::Failed,
                EffectState::Unknown,
                Evidence::Uncertain,
                "command plugin session closed; state was lost and effects may have occurred"
                    .to_owned(),
                false,
            ),
            Err(Failure::SessionRevoked) => (
                ExecutionStatus::Cancelled,
                EffectState::Unknown,
                Evidence::Uncertain,
                "command plugin was disabled during execution; effects may have occurred"
                    .to_owned(),
                false,
            ),
            Err(Failure::Disabled) => (
                ExecutionStatus::Denied,
                EffectState::NotStarted,
                Evidence::HostObserved,
                "command plugin was disabled".to_owned(),
                false,
            ),
            Err(Failure::Permission) => (
                ExecutionStatus::Denied,
                EffectState::NotStarted,
                Evidence::HostObserved,
                "exec write directory is not authorized".to_owned(),
                false,
            ),
            Ok((output, truncated)) => (
                ExecutionStatus::Succeeded,
                EffectState::Unknown,
                Evidence::HostObserved,
                output,
                truncated,
            ),
            Err(Failure::Cancelled) => (
                ExecutionStatus::Cancelled,
                EffectState::Unknown,
                Evidence::Uncertain,
                "command cancelled; effects may have occurred".to_owned(),
                false,
            ),
            Err(Failure::TimedOut) => (
                ExecutionStatus::TimedOut,
                EffectState::Unknown,
                Evidence::Uncertain,
                "command timed out; effects may have occurred".to_owned(),
                false,
            ),
            Err(Failure::Exit(output, truncated)) => (
                ExecutionStatus::Failed,
                EffectState::Unknown,
                Evidence::HostObserved,
                output,
                truncated,
            ),
            Err(Failure::SessionClosed(output)) => (
                ExecutionStatus::Failed,
                EffectState::Unknown,
                Evidence::Uncertain,
                output,
                false,
            ),
            Err(Failure::Invalid) => (
                ExecutionStatus::Failed,
                EffectState::NotStarted,
                Evidence::HostObserved,
                "argv is invalid".to_owned(),
                false,
            ),
            Err(Failure::Unavailable(reason)) => (
                ExecutionStatus::Denied,
                EffectState::NotStarted,
                Evidence::HostObserved,
                reason.message().to_owned(),
                false,
            ),
            Err(Failure::Spawn) => (
                ExecutionStatus::Failed,
                EffectState::NotStarted,
                Evidence::HostObserved,
                "sandboxed command could not start".to_owned(),
                false,
            ),
            #[cfg(target_os = "macos")]
            Err(Failure::Scratch) => (
                ExecutionStatus::Failed,
                EffectState::NotStarted,
                Evidence::HostObserved,
                "plugin temporary directory could not be created".to_owned(),
                false,
            ),
            Err(Failure::Input) => (
                ExecutionStatus::Failed,
                EffectState::Unknown,
                Evidence::Uncertain,
                "sandboxed command did not receive its complete input".to_owned(),
                false,
            ),
            Err(_) => (
                ExecutionStatus::Failed,
                EffectState::Unknown,
                Evidence::Uncertain,
                "sandboxed command failed".to_owned(),
                false,
            ),
        };
        ToolOutcome::from_bounded_content(status, effect, evidence, content, truncated)
            .and_then(|o| o.enforce_budget(context.output_budget_bytes()))
            .unwrap_or_else(|_| {
                ToolOutcome::new(
                    ExecutionStatus::Failed,
                    EffectState::Unknown,
                    Evidence::Uncertain,
                    "command output could not be bounded",
                    false,
                )
                .expect("static outcome")
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CapturedOutput, SandboxedExecutor, abort_unreadable_pipes, both_pipes_nonblocking,
        cleanup_complete, drain_pipe, wait_result_reaped,
    };
    use std::io::{self, Cursor, Read};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_ROOTS: AtomicUsize = AtomicUsize::new(0);

    #[cfg(target_os = "macos")]
    #[test]
    fn plugin_read_grant_is_read_only_and_enables_private_mach_registration() {
        let base = std::env::temp_dir().join(format!(
            "nexus-plugin-grant-profile-{}-{}",
            std::process::id(),
            TEST_ROOTS.fetch_add(1, Ordering::Relaxed)
        ));
        let root = base.join("root");
        let dependency = base.join("runtime");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dependency).unwrap();
        let dependency = dependency.canonicalize().unwrap();
        assert!(
            SandboxedExecutor::plugin_read_directory(std::path::Path::new("/Applications"))
                .is_err()
        );
        let executor = SandboxedExecutor::with_root(&root)
            .unwrap()
            .with_plugin_read_directory(&dependency)
            .unwrap();
        let scratch = std::path::Path::new("/private/tmp/private-plugin-scratch");
        let command = executor.command(&["/usr/bin/true"], None, Some(scratch));
        let profile = command.get_args().nth(1).unwrap().to_str().unwrap();
        let dependency = super::sbpl_quote(dependency.to_str().unwrap());
        assert!(profile.contains(&format!("(allow file-read* (subpath \"{dependency}\"))")));
        assert!(profile.contains(&format!("(deny file-write* (subpath \"{dependency}\"))")));
        assert!(profile.contains("(allow mach-register)"));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn plugin_private_socket_rule_is_path_scoped_even_offline() {
        use std::path::Path;
        let mut executor = SandboxedExecutor::with_root(Path::new(env!("CARGO_MANIFEST_DIR")))
            .unwrap()
            .with_network_access(false);
        executor.backend = super::Backend::MacOs("/usr/bin/sandbox-exec".into());
        let scratch = Path::new("/private/tmp/private-plugin-scratch");
        let command = executor.command(&["/usr/bin/true"], None, Some(scratch));
        let profile = command.get_args().nth(1).unwrap().to_str().unwrap();
        assert!(profile.contains("(allow network-bind (local unix-socket (subpath \"/private/tmp/private-plugin-scratch\")))"));
        assert!(profile.contains(
            "(allow file-read* file-write* (subpath \"/private/tmp/private-plugin-scratch\"))"
        ));
        assert!(!profile.contains("(allow mach-register)"));
        assert!(!profile.contains("(allow network-outbound)"));
        let command = executor.command(&["/usr/bin/true"], None, None);
        assert!(
            !command
                .get_args()
                .nth(1)
                .unwrap()
                .to_str()
                .unwrap()
                .contains("network-bind")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_resolver_metadata_is_granted_only_when_network_is_enabled() {
        for enabled in [false, true] {
            let mut executor =
                SandboxedExecutor::with_root(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))
                    .unwrap()
                    .with_network_access(enabled);
            executor.backend = super::Backend::MacOs("/usr/bin/sandbox-exec".into());
            let command = executor.command(&["/usr/bin/true"], None, None);
            let profile = command.get_args().nth(1).unwrap().to_str().unwrap();
            assert_eq!(
                profile.contains("(allow file-read-metadata (literal \"/var\"))"),
                enabled
            );
            assert!(!profile.contains("(allow file-read* (subpath \"/var\"))"));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn network_selection_only_changes_network_namespace_sharing() {
        let root = std::env::temp_dir().join(format!("nexus-network-args-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        for enabled in [false, true] {
            let mut executor = SandboxedExecutor::with_root(&root)
                .unwrap()
                .with_network_access(enabled);
            // Command construction can be tested without a provisioned bwrap.
            executor.backend = super::Backend::Linux("/usr/bin/bwrap".into());
            let command = executor.command(&["/usr/bin/true"], None, None);
            let args: Vec<_> = command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            for required in [
                "--unshare-all",
                "--new-session",
                "--die-with-parent",
                "--proc",
                "--dev",
                "--bind",
            ] {
                assert!(args.iter().any(|arg| arg == required));
            }
            assert_eq!(
                args.iter().filter(|arg| *arg == "--share-net").count(),
                usize::from(enabled)
            );
        }
        std::fs::remove_dir(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn plugin_scratch_uses_a_private_mount_without_replacing_the_project() {
        let root = std::env::temp_dir().join(format!("nexus-plugin-mount-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let mut executor = SandboxedExecutor::with_root(&root).unwrap();
        executor.backend = super::Backend::Linux("/usr/bin/bwrap".into());
        let scratch = std::path::Path::new("/run/nexus-plugin-tmp");
        let command = executor.command(&["/usr/bin/true"], None, Some(scratch));
        let args: Vec<_> = command.get_args().collect();
        assert!(
            args.windows(2)
                .any(|a| a[0] == "--tmpfs" && a[1] == scratch.as_os_str())
        );
        assert!(
            args.windows(3)
                .any(|a| a[0] == "--bind" && a[1] == root.as_os_str() && a[2] == root.as_os_str())
        );
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn executor_construction_defers_sandbox_probe() {
        let root = std::env::temp_dir().join(format!(
            "nexus-exec-lazy-probe-{}-{}",
            std::process::id(),
            TEST_ROOTS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).expect("test root is created");
        let executor = SandboxedExecutor::with_root(&root).expect("valid test root");
        assert!(executor.probe.get().is_none());
        drop(executor);
        std::fs::remove_dir_all(&root).expect("test root is removed");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn concurrent_probe_failure_is_cached_and_fails_closed() {
        use super::{Backend, SandboxFailure};
        use std::os::unix::fs::PermissionsExt;
        use std::sync::Arc;

        let root = std::env::temp_dir().join(format!(
            "nexus-exec-probe-failure-{}-{}",
            std::process::id(),
            TEST_ROOTS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let program = root.join("fake-bwrap");
        let marker = root.join("probes");
        std::fs::write(
            &program,
            format!("#!/bin/sh\necho probe >> '{}'\nexit 1\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut executor = SandboxedExecutor::with_root(&root).unwrap();
        executor.backend = Backend::Linux(program);
        let executor = Arc::new(executor);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let executor = Arc::clone(&executor);
                scope.spawn(move || {
                    assert!(matches!(executor.probe(), Err(SandboxFailure::ProbeFailed)))
                });
            }
        });
        assert_eq!(std::fs::read_to_string(marker).unwrap().lines().count(), 1);
        assert!(!executor.sandbox_available());
        drop(executor);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn probe_timeout_is_cached_and_child_is_stopped() {
        use super::{Backend, SandboxFailure};
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "nexus-exec-probe-timeout-{}-{}",
            std::process::id(),
            TEST_ROOTS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let program = root.join("fake-bwrap");
        let marker = root.join("finished");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\n/bin/sleep 3\n/usr/bin/touch '{}'\n",
                marker.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut executor = SandboxedExecutor::with_root(&root).unwrap();
        executor.backend = Backend::Linux(program);
        assert!(matches!(executor.probe(), Err(SandboxFailure::ProbeFailed)));
        assert!(!executor.sandbox_available());
        std::thread::sleep(std::time::Duration::from_millis(1200));
        assert!(!marker.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn deadline_during_probe_prevents_command_spawn() {
        use super::Backend;
        use nexus_core::{
            ApprovedScope, CallId, CancellationToken, ExecutionStatus, M0_REVISION, NormalizedArgs,
            RunId, ToolCall, ToolContext, ToolId, ToolPort, TurnId,
        };
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "nexus-exec-probe-deadline-{}-{}",
            std::process::id(),
            TEST_ROOTS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let program = root.join("fake-bwrap");
        let marker = root.join("launches");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\necho launch >> '{}'\n/bin/sleep 0.3\n",
                marker.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut executor = SandboxedExecutor::with_root(&root).unwrap();
        executor.backend = Backend::Linux(program);
        let call = ToolCall::new(
            RunId::new("run").unwrap(),
            TurnId::new("turn").unwrap(),
            CallId::new("call").unwrap(),
            ToolId::new("host_exec", M0_REVISION).unwrap(),
            NormalizedArgs::new(r#"{"argv":["/usr/bin/true"]}"#).unwrap(),
        );
        let context = ToolContext::new(
            4096,
            std::time::Duration::ZERO,
            false,
            ApprovedScope::new("command:test").unwrap(),
        )
        .unwrap()
        .with_control(
            CancellationToken::new(),
            std::time::Instant::now() + std::time::Duration::from_millis(100),
        );
        let result = executor.execute(&call, &context);
        assert_eq!(result.status(), ExecutionStatus::TimedOut);
        assert_eq!(std::fs::read_to_string(marker).unwrap().lines().count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn cancellation_during_probe_prevents_command_spawn() {
        use super::Backend;
        use nexus_core::{
            ApprovedScope, CallId, CancellationToken, ExecutionStatus, M0_REVISION, NormalizedArgs,
            RunId, ToolCall, ToolContext, ToolId, ToolPort, TurnId,
        };
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "nexus-exec-probe-cancel-{}-{}",
            std::process::id(),
            TEST_ROOTS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let program = root.join("fake-bwrap");
        let marker = root.join("launches");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\necho launch >> '{}'\n/bin/sleep 0.3\n",
                marker.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut executor = SandboxedExecutor::with_root(&root).unwrap();
        executor.backend = Backend::Linux(program);
        let call = ToolCall::new(
            RunId::new("run").unwrap(),
            TurnId::new("turn").unwrap(),
            CallId::new("call").unwrap(),
            ToolId::new("host_exec", M0_REVISION).unwrap(),
            NormalizedArgs::new(r#"{"argv":["/usr/bin/true"]}"#).unwrap(),
        );
        let token = CancellationToken::new();
        let cancel = token.clone();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            cancel.cancel();
        });
        let context = ToolContext::new(
            4096,
            std::time::Duration::ZERO,
            false,
            ApprovedScope::new("command:test").unwrap(),
        )
        .unwrap()
        .with_control(
            token,
            std::time::Instant::now() + std::time::Duration::from_secs(2),
        );
        let result = executor.execute(&call, &context);
        canceller.join().unwrap();
        assert_eq!(result.status(), ExecutionStatus::Cancelled);
        assert_eq!(std::fs::read_to_string(marker).unwrap().lines().count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn output_limit_caps_retention_but_drain_continues_to_eof() {
        let input = Cursor::new(b"abcdefghij".to_vec());
        let mut output = CapturedOutput::new(4);
        let mut input = input;
        drain_pipe(&mut input, &mut output).unwrap();
        assert_eq!(output.bytes, b"abcd");
        assert!(output.truncated);
        assert!(output.eof);
        assert_eq!(input.position(), 10);
    }

    struct EndlessReader(usize);

    impl Read for EndlessReader {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0 += 1;
            buffer.fill(b'x');
            Ok(buffer.len())
        }
    }

    #[test]
    fn busy_pipe_drain_yields_after_its_fairness_quantum() {
        let mut reader = EndlessReader(0);
        let mut output = CapturedOutput::new(4);
        drain_pipe(&mut reader, &mut output).unwrap();
        assert_eq!(reader.0, 8);
        assert_eq!(output.bytes, b"xxxx");
        assert!(output.truncated);
        assert!(!output.eof);
    }

    #[test]
    fn cleanup_requires_child_exit_and_eof_on_both_pipes() {
        assert!(!cleanup_complete(true, false, true));
        assert!(!cleanup_complete(true, true, false));
        assert!(!cleanup_complete(false, true, true));
        assert!(cleanup_complete(true, true, true));
    }

    #[test]
    fn one_sided_nonblocking_setup_failure_is_not_accepted() {
        assert!(!both_pipes_nonblocking(
            Ok::<(), io::Error>(()),
            Err(io::Error::other("injected"))
        ));
        assert!(!both_pipes_nonblocking(
            Err(io::Error::other("injected")),
            Ok::<(), io::Error>(())
        ));
        assert!(both_pipes_nonblocking(
            Ok::<(), io::Error>(()),
            Ok::<(), io::Error>(())
        ));
    }

    #[test]
    fn persistent_read_and_wait_errors_do_not_complete_cleanup() {
        struct FailingReader;
        impl Read for FailingReader {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("injected read failure"))
            }
        }

        let mut reader = FailingReader;
        let mut output = CapturedOutput::new(16);
        assert!(drain_pipe(&mut reader, &mut output).is_err());
        assert!(!output.eof);
        assert!(!wait_result_reaped::<(), _>(Err(io::Error::other(
            "injected wait failure"
        ))));
        assert!(!cleanup_complete(false, output.eof, true));
    }

    #[test]
    fn unreadable_pipe_cleanup_closes_reads_without_blocking_drain() {
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("yes")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().expect("test child starts");
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        abort_unreadable_pipes(&mut child, stdout, stderr);
        assert!(
            child
                .try_wait()
                .expect("child status is readable")
                .is_some()
        );
    }
}
