use std::io;
use std::mem::{size_of, size_of_val};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};

use super::{Handle, check};

const PIPE_BYTES: usize = 4096;
const RETAINED_BYTES: usize = 1024;

pub(crate) struct ChildStdio {
    stdin: Handle,
    stdout: Handle,
    stderr: Handle,
}

impl ChildStdio {
    pub(super) fn handles(&self) -> [HANDLE; 3] {
        [self.stdin.0, self.stdout.0, self.stderr.0]
    }
}

#[derive(Debug, Default)]
pub(crate) struct Stream {
    pub bytes: Vec<u8>,
    pub total: usize,
}

#[derive(Debug, Default)]
pub(crate) struct ProbeOutput {
    pub stdout: Stream,
    pub stderr: Stream,
}

pub(crate) struct Capture {
    stdout: Handle,
    stderr: Handle,
    output: ProbeOutput,
}

impl Capture {
    pub(crate) fn new() -> io::Result<(Self, ChildStdio)> {
        let (stdin, input) = pipe()?;
        let (stdout, child_stdout) = pipe()?;
        let (stderr, child_stderr) = pipe()?;
        for handle in [&input, &stdout, &stderr] {
            // SAFETY: each handle belongs to the probe and is not used by a child.
            check(
                unsafe { SetHandleInformation(handle.0, HANDLE_FLAG_INHERIT, 0) },
                "make host pipe end non-inheritable",
            )?;
        }
        // A single fixture byte fits in the pipe before the child starts.
        // Closing the writer now makes EOF deterministic after the byte.
        let marker = [b'n'];
        let mut written = 0;
        // SAFETY: the write end, input buffer, and output count are live.
        check(
            unsafe {
                WriteFile(
                    input.0,
                    marker.as_ptr(),
                    size_of_val(&marker) as u32,
                    &mut written,
                    null_mut(),
                )
            },
            "write fixed probe stdin",
        )?;
        if written != marker.len() as u32 {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "incomplete probe stdin",
            ));
        }
        drop(input);
        Ok((
            Self {
                stdout,
                stderr,
                output: ProbeOutput::default(),
            },
            ChildStdio {
                stdin,
                stdout: child_stdout,
                stderr: child_stderr,
            },
        ))
    }

    pub(super) fn drain(&mut self) -> io::Result<()> {
        // Bound work between lifecycle checks even if the child's output does
        // not stop. Both pipes are drained every iteration after retention caps.
        for _ in 0..4 {
            read_available(&self.stdout, &mut self.output.stdout)?;
            read_available(&self.stderr, &mut self.output.stderr)?;
        }
        Ok(())
    }

    pub(super) fn finish(&mut self) -> io::Result<()> {
        // The job reports no active processes and the host closed its copies
        // of the child ends. Still require both pipes to report EOF.
        let mut stdout_eof = false;
        let mut stderr_eof = false;
        for _ in 0..32 {
            stdout_eof = read_available(&self.stdout, &mut self.output.stdout)?;
            stderr_eof = read_available(&self.stderr, &mut self.output.stderr)?;
            if stdout_eof && stderr_eof {
                return Ok(());
            }
        }
        Err(io::Error::other(format!(
            "EOF could not be confirmed after job cleanup (stdout: eof={stdout_eof}, {} bytes read; stderr: eof={stderr_eof}, {} bytes read)",
            self.output.stdout.total, self.output.stderr.total
        )))
    }

    pub(crate) fn into_output(self) -> ProbeOutput {
        self.output
    }
}

fn pipe() -> io::Result<(Handle, Handle)> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    let mut read = null_mut();
    let mut write = null_mut();
    // SAFETY: both output slots and the security attributes are valid.
    check(
        unsafe { CreatePipe(&mut read, &mut write, &attributes, PIPE_BYTES as u32) },
        "create probe pipe",
    )?;
    Ok((Handle(read), Handle(write)))
}

fn read_available(pipe: &Handle, output: &mut Stream) -> io::Result<bool> {
    let mut available = 0;
    // SAFETY: this is the only reader; only a byte count is requested.
    if unsafe {
        PeekNamedPipe(
            pipe.0,
            null_mut(),
            0,
            null_mut(),
            &mut available,
            null_mut(),
        )
    } == 0
    {
        return pipe_error("peek probe pipe");
    }
    if available == 0 {
        return Ok(false);
    }
    let mut buffer = [0; PIPE_BYTES];
    let mut bytes = 0;
    // SAFETY: `available` bytes have already arrived and no other reader can
    // consume them. The buffer spans the exact requested read.
    if unsafe {
        ReadFile(
            pipe.0,
            buffer.as_mut_ptr(),
            available.min(PIPE_BYTES as u32),
            &mut bytes,
            null_mut(),
        )
    } == 0
    {
        return pipe_error("read probe pipe");
    }
    let bytes = bytes as usize;
    output.total = output.total.saturating_add(bytes);
    let keep = (RETAINED_BYTES - output.bytes.len()).min(bytes);
    output.bytes.extend_from_slice(&buffer[..keep]);
    Ok(false)
}

fn pipe_error(operation: &str) -> io::Result<bool> {
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
        Ok(true)
    } else {
        Err(io::Error::other(format!("{operation}: {error}")))
    }
}
