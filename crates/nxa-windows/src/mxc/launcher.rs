use std::io::{self, Read};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::ptr::null_mut;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::ERROR_BROKEN_PIPE;
use windows_sys::Win32::System::Pipes::PeekNamedPipe;

use super::NetworkPolicy;
use super::admission::{MAX_PROBE_BYTES, validate_probe};

#[cfg(feature = "mxc-internal")]
mod executor;
#[cfg(feature = "mxc-internal")]
mod internal;
#[cfg(feature = "mxc-beta")]
pub(super) use internal::run_with_private_root;
#[cfg(feature = "mxc-internal")]
pub use internal::{
    InternalCompletion, InternalFailure, InternalOutput, InternalStaging, run_internal,
};
#[cfg(feature = "mxc-internal")]
mod protection;
#[cfg(feature = "mxc-internal")]
pub use protection::InternalProtection;
#[cfg(test)]
mod lifecycle;
#[cfg(test)]
mod smoke;
#[cfg(any(test, feature = "mxc-internal"))]
mod staging;

const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(2);
const STOP_DRAIN_TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(10);

/// Run only the pinned executor's detection-only `--probe --config` mode.
///
/// The host must keep the verified executor, its directory, and the exact
/// request file in trusted locations. `network` must describe that request.
/// Success is compatibility evidence, not launch authorization. No workload
/// is started by this API.
pub fn probe_config(executor: &Path, config: &Path, network: NetworkPolicy) -> io::Result<()> {
    let mut command = executor_command(executor, config, Mode::Probe)?;
    let output = run_capture(&mut command, PROBE_TIMEOUT, MAX_PROBE_BYTES)?;
    validate_probe(output.status.success(), &output.stdout, network)
}

enum Mode {
    Probe,
    #[cfg(any(test, feature = "mxc-internal"))]
    FixtureLaunch,
}

fn executor_command(executor: &Path, config: &Path, mode: Mode) -> io::Result<Command> {
    let executable = executor
        .to_str()
        .filter(|_| {
            executor
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("wxc-exec.exe"))
        })
        .ok_or_else(|| super::invalid("expected the trusted MXC executor path"))?;
    super::encode_command_line(executable, &[])?;
    let config_text = config
        .to_str()
        .filter(|_| {
            config
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        })
        .ok_or_else(|| super::invalid("expected an absolute MXC request file path"))?;
    super::request::validate_policy_path(config_text)?;

    let mut command = Command::new(executor);
    if matches!(mode, Mode::Probe) {
        command.arg("--probe");
    }
    command
        .current_dir(executor.parent().expect("validated absolute executable"))
        .arg("--config")
        .arg(config)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in ["SystemRoot", "SystemDrive", "LOCALAPPDATA"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    Ok(command)
}

struct Output {
    status: ExitStatus,
    stdout: Vec<u8>,
    completion: Completion,
    // Capture both streams through EOF; production probe diagnostics stay private.
    #[cfg(test)]
    stderr: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
enum Completion {
    Exited,
    Cancelled,
    HostDeadline,
}

fn run_capture(
    command: &mut Command,
    timeout: Duration,
    capture_limit: usize,
) -> io::Result<Output> {
    let output = run_controlled(command, timeout, capture_limit, |_, _| Ok(false))?;
    if output.completion != Completion::Exited {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "MXC executor exceeded its deadline",
        ));
    }
    Ok(output)
}

fn run_controlled(
    command: &mut Command,
    timeout: Duration,
    capture_limit: usize,
    cancel_requested: impl FnMut(&[u8], &[u8]) -> io::Result<bool>,
) -> io::Result<Output> {
    let mut child = command.spawn()?;
    let result = capture(&mut child, timeout, capture_limit, cancel_requested);
    if result.is_err() {
        stop_executor(&mut child)?;
    }
    result
}

fn capture(
    child: &mut Child,
    timeout: Duration,
    capture_limit: usize,
    mut cancel_requested: impl FnMut(&[u8], &[u8]) -> io::Result<bool>,
) -> io::Result<Output> {
    let stdout = child.stdout.take().expect("piped MXC stdout");
    let stderr = child.stderr.take().expect("piped MXC stderr");
    let mut stdout = Capture::new(stdout, capture_limit);
    let mut stderr = Capture::new(stderr, capture_limit);
    let mut deadline = Instant::now() + timeout;
    let mut completion = Completion::Exited;
    loop {
        stdout.read_available()?;
        stderr.read_available()?;
        let status = child.try_wait()?;
        if let Some(status) = status
            && stdout.eof
            && stderr.eof
        {
            return Ok(Output {
                status,
                stdout: stdout.bytes,
                completion,
                #[cfg(test)]
                stderr: stderr.bytes,
            });
        }
        if Instant::now() >= deadline {
            if completion != Completion::Exited || status.is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "MXC executor exit or pipe EOF not confirmed",
                ));
            }
            child.kill()?;
            completion = Completion::HostDeadline;
            deadline = Instant::now() + STOP_DRAIN_TIMEOUT;
        } else if completion == Completion::Exited
            && status.is_none()
            && cancel_requested(&stdout.bytes, &stderr.bytes)?
        {
            // Terminate only the executor owned by this call, never a workload PID.
            child.kill()?;
            completion = Completion::Cancelled;
            deadline = Instant::now() + STOP_DRAIN_TIMEOUT;
        }
        thread::sleep(deadline.saturating_duration_since(Instant::now()).min(POLL));
    }
}

fn stop_executor(child: &mut Child) -> io::Result<()> {
    if child.try_wait()?.is_none() {
        if let Err(error) = child.kill()
            && child.try_wait()?.is_none()
        {
            return Err(error);
        }
        let deadline = Instant::now() + CLEANUP_TIMEOUT;
        while child.try_wait()?.is_none() {
            sleep_until(deadline, "MXC executor cleanup not confirmed")?;
        }
    }
    Ok(())
}

fn sleep_until(deadline: Instant, message: &'static str) -> io::Result<()> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(io::Error::new(io::ErrorKind::TimedOut, message));
    }
    thread::sleep(remaining.min(POLL));
    Ok(())
}

struct Capture<R> {
    reader: R,
    limit: usize,
    bytes: Vec<u8>,
    eof: bool,
}

impl<R: Read + AsRawHandle> Capture<R> {
    fn new(reader: R, limit: usize) -> Self {
        Self {
            reader,
            limit,
            bytes: Vec::new(),
            eof: false,
        }
    }

    fn read_available(&mut self) -> io::Result<()> {
        if self.eof {
            return Ok(());
        }
        let mut available = 0;
        // SAFETY: this struct owns the live pipe and is its only reader.
        if unsafe {
            PeekNamedPipe(
                self.reader.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut available,
                null_mut(),
            )
        } == 0
        {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
                self.eof = true;
                return Ok(());
            }
            return Err(error);
        }
        if exceeds_capture_limit(self.limit, self.bytes.len(), available as usize) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "MXC executor stream exceeded its limit",
            ));
        }
        if available > 0 {
            let mut chunk = [0; 4096];
            let count = (available as usize).min(chunk.len());
            // Only read bytes known to be available; there is no competing reader.
            let n = self.reader.read(&mut chunk[..count])?;
            self.eof = n == 0;
            self.bytes.extend_from_slice(&chunk[..n]);
        }
        Ok(())
    }
}

fn exceeds_capture_limit(limit: usize, captured: usize, available: usize) -> bool {
    available > limit.saturating_sub(captured)
}

#[cfg(test)]
mod capture_limit_tests {
    use super::*;

    // The production host capture bound; probes keep the smaller probe bound.
    const HOST_EXEC_CAPTURE_BYTES: usize = 65_536;

    #[test]
    fn capture_limit_is_independent_of_the_probe_limit() {
        assert!(exceeds_capture_limit(MAX_PROBE_BYTES, MAX_PROBE_BYTES, 1));
        assert!(!exceeds_capture_limit(
            HOST_EXEC_CAPTURE_BYTES,
            MAX_PROBE_BYTES,
            MAX_PROBE_BYTES
        ));
        assert!(exceeds_capture_limit(
            HOST_EXEC_CAPTURE_BYTES,
            HOST_EXEC_CAPTURE_BYTES,
            1
        ));
    }
}
