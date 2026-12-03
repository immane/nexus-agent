//! Test-only byte transport for the fixed MXC workload.

use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const OUTPUT_LIMIT: usize = 128 * 1024;
const PAYLOAD_SIZE: usize = 65_536;
const STDIN_PREFIX: &[u8] = b"nxa-stdin=";
const EXPECTED_STDOUT: &[u8] = b"nxa-stdin=110,-1\nnxa-out:";
const STDERR_MARKER: &[u8] = b"nxa-err:";

fn main() -> ExitCode {
    match run(std::env::args_os().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            println!("raw stdio: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<OsString>) -> io::Result<()> {
    let [mode, exe, cwd, value] = args.as_slice() else {
        return Err(io::Error::other(
            "expected mode, executable, cwd, and fixture argument",
        ));
    };
    if !Path::new(exe).is_absolute() || !Path::new(cwd).is_absolute() {
        return Err(io::Error::other("fixture paths must be absolute"));
    }
    let mut command = Command::new(exe);
    command.current_dir(cwd);
    let filename = Path::new(exe).file_name().unwrap_or_default();
    if mode == "host" && filename.eq_ignore_ascii_case("powershell.exe") {
        let encoded = value
            .to_str()
            .filter(|text| {
                !text.is_empty()
                    && text.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=')
                    })
            })
            .ok_or_else(|| io::Error::other("invalid encoded fixture"))?;
        command.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            encoded,
        ]);
        command
            .env_remove("NXA_MXC_BETA_CHILD")
            .env_remove("NXA_MXC_BETA_TREE");
    } else if (mode == "mxc" || mode == "mxc-foreground")
        && filename.eq_ignore_ascii_case("wxc-exec.exe")
        && Path::new(value).is_absolute()
        && Path::new(value).parent() == Some(Path::new(cwd))
        && Path::new(value).extension() == Some(OsStr::new("json"))
    {
        command.arg("--config").arg(value);
    } else {
        return Err(io::Error::other("invalid fixed fixture launch"));
    }
    let pipe = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            io::Error::other(format!(
                "fixture process launch failed ({:?})",
                error.kind()
            ))
        })?;
    let mut child = ChildGuard(pipe);
    let deadline = Instant::now() + Duration::from_secs(20);
    let stdout = drain(child.0.stdout.take().expect("stdout pipe"));
    let stderr = drain(child.0.stderr.take().expect("stderr pipe"));
    let mut stdin = child.0.stdin.take().expect("stdin pipe");
    // File bytes, not a text writer. Closing the pipe delivers EOF.
    let input = stdin.write_all(b"n");
    drop(stdin);
    let status = loop {
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other(
                "host watchdog expired before process exit",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let stdout = receive(stdout, deadline, "stdout")?;
    let stderr = receive(stderr, deadline, "stderr")?;
    let observed = stdin_observation(&stdout.bytes);
    let stderr_block = fixture_stderr(&stderr);
    println!(
        "raw stdio: exit={:?}; stdin={observed:?}; stdout={}; stderr={}; both streams reached EOF",
        status.code(),
        stdout.length,
        stderr.length,
    );
    match stderr_block {
        Some((before, after)) => {
            println!("fixture stderr: complete; before={before}; after={after}")
        }
        None => {
            println!("fixture stderr: not confirmed (missing, ambiguous, altered, or over cap)")
        }
    }
    input.map_err(|error| {
        io::Error::other(format!("raw stdin write failed ({:?})", error.kind()))
    })?;
    if !status.success() {
        return Err(io::Error::other(
            "fixture process did not exit successfully",
        ));
    }
    // Both controls reject every extra byte. Only the foreground-exit
    // differential permits surrounding stderr, whose origin is unknown.
    if !exact_stdout(&stdout)
        || !(stderr_block == Some((0, 0)) || (mode == "mxc-foreground" && stderr_block.is_some()))
    {
        return Err(io::Error::other(
            "fixture stdin, stdout, or stderr content did not match",
        ));
    }
    Ok(())
}

fn exact_stdout(stdout: &Output) -> bool {
    stdout.length == EXPECTED_STDOUT.len() + PAYLOAD_SIZE
        && stdout
            .bytes
            .strip_prefix(EXPECTED_STDOUT)
            .is_some_and(|body| body.len() == PAYLOAD_SIZE && body.iter().all(|&byte| byte == b'o'))
}

fn fixture_stderr(stderr: &Output) -> Option<(usize, usize)> {
    // If any data was not retained we cannot prove uniqueness of the marker.
    if stderr.length != stderr.bytes.len() {
        return None;
    }
    let mut markers = stderr
        .bytes
        .windows(STDERR_MARKER.len())
        .enumerate()
        .filter(|(_, window)| *window == STDERR_MARKER);
    let (start, _) = markers.next()?;
    if markers.next().is_some() {
        return None;
    }
    let payload_start = start + STDERR_MARKER.len();
    let end = payload_start + PAYLOAD_SIZE;
    let payload = stderr.bytes.get(payload_start..end)?;
    payload
        .iter()
        .all(|&byte| byte == b'e')
        .then(|| (start, stderr.length - end))
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

struct Output {
    bytes: Vec<u8>,
    length: usize,
}

fn drain(mut reader: impl Read + Send + 'static) -> mpsc::Receiver<io::Result<Output>> {
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = sender.send(collect(&mut reader));
    });
    receiver
}

fn collect(reader: &mut impl Read) -> io::Result<Output> {
    let mut bytes = Vec::new();
    let mut length = 0usize;
    let mut chunk = [0; 8192];
    loop {
        let n = reader.read(&mut chunk)?;
        if n == 0 {
            return Ok(Output { bytes, length });
        }
        length = length.saturating_add(n);
        bytes.extend_from_slice(&chunk[..n.min(OUTPUT_LIMIT.saturating_sub(bytes.len()))]);
    }
}

fn receive(
    receiver: mpsc::Receiver<io::Result<Output>>,
    deadline: Instant,
    stream: &str,
) -> io::Result<Output> {
    receiver
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| io::Error::other(format!("{stream} EOF was not observed")))?
}

fn stdin_observation(stdout: &[u8]) -> Option<(i16, i16)> {
    // Print only two numeric fixture results, never child text or diagnostics.
    let line = std::str::from_utf8(stdout.get(..stdout.iter().position(|&b| b == b'\n')?)?).ok()?;
    let (a, b) = line
        .strip_prefix(std::str::from_utf8(STDIN_PREFIX).ok()?)?
        .split_once(',')?;
    let range = -1..=255;
    let a = a.parse::<i16>().ok().filter(|n| range.contains(n))?;
    let b = b.parse::<i16>().ok().filter(|n| range.contains(n))?;
    Some((a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(prefix: &[u8], body: u8) -> Output {
        let mut bytes = prefix.to_vec();
        bytes.resize(bytes.len() + PAYLOAD_SIZE, body);
        Output {
            length: bytes.len(),
            bytes,
        }
    }

    #[test]
    fn exact_streams_and_numeric_input_observation() {
        let mut stdout = fixture(EXPECTED_STDOUT, b'o');
        assert!(exact_stdout(&stdout));
        assert_eq!(stdin_observation(&stdout.bytes), Some((110, -1)));
        assert_eq!(stdin_observation(b"nxa-stdin=239,187\n"), Some((239, 187)));
        assert_eq!(stdin_observation(b"nxa-stdin=110,sensitive\n"), None);
        stdout.bytes.push(b'o');
        stdout.length += 1;
        assert!(!exact_stdout(&stdout));
        stdout.bytes.pop();
        stdout.length -= 1;
        stdout.bytes[PAYLOAD_SIZE] = b'e';
        assert!(!exact_stdout(&stdout));
    }

    #[test]
    fn stderr_counts_surrounding_bytes_but_rejects_malformed_or_duplicate_blocks() {
        let mut stderr = fixture(STDERR_MARKER, b'e');
        assert_eq!(fixture_stderr(&stderr), Some((0, 0)));
        stderr.bytes.splice(..0, [b'd'; 627]);
        stderr.length = stderr.bytes.len();
        assert_eq!(fixture_stderr(&stderr), Some((627, 0)));
        stderr.bytes.extend_from_slice(b"surrounding bytes");
        stderr.length = stderr.bytes.len();
        assert_eq!(fixture_stderr(&stderr), Some((627, 17)));
        stderr.length += 1;
        assert_eq!(fixture_stderr(&stderr), None, "capture was truncated");
        stderr.length -= 1;
        let index = 627 + STDERR_MARKER.len() + PAYLOAD_SIZE - 1;
        stderr.bytes[index] = b'x';
        assert_eq!(fixture_stderr(&stderr), None, "payload was altered");
        stderr.bytes[index] = b'e';
        stderr.bytes.extend_from_slice(STDERR_MARKER);
        stderr.length = stderr.bytes.len();
        assert_eq!(fixture_stderr(&stderr), None, "marker was duplicated");
        stderr.bytes.truncate(index);
        stderr.length = stderr.bytes.len();
        assert_eq!(fixture_stderr(&stderr), None, "payload was incomplete");
    }

    #[test]
    fn captures_at_most_cap_but_drains_every_byte() {
        let data = vec![1; OUTPUT_LIMIT + 100];
        let output = collect(&mut data.as_slice()).unwrap();
        assert_eq!(output.length, data.len());
        assert_eq!(output.bytes.len(), OUTPUT_LIMIT);
    }
}
