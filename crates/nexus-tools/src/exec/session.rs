//! One bounded request/response channel per registered session plugin.

use super::*;
use std::{
    process::{Child, ChildStdin, ChildStdout},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
    },
};

const IDLE: Duration = Duration::from_secs(120);
const TICK: Duration = Duration::from_millis(50);
const CLOSE_GRACE: Duration = Duration::from_secs(5);
const MAX_WORKERS: usize = 8;
const INPUT_FRAME_LIMIT: usize = 32 * 1024;
const OUTPUT_FRAME_LIMIT: usize = 64 * 1024;
static WORKERS: AtomicUsize = AtomicUsize::new(0);
// These integration-style unit tests share the host's limited probe slots.
#[cfg(all(test, target_os = "macos"))]
pub(crate) static TEST_PROBE: Mutex<()> = Mutex::new(());

type Reply = Result<(String, bool), Failure>;

struct Request {
    frame: Vec<u8>,
    context: ToolContext,
    reply: SyncSender<Reply>,
}

pub(crate) struct PluginSession {
    argv: Arc<[String]>,
    worker: Mutex<Option<Worker>>,
    idle: Duration,
}

struct Worker {
    send: Option<SyncSender<Request>>,
    thread: thread::JoinHandle<()>,
}

impl PluginSession {
    pub(crate) fn new(argv: Vec<String>) -> Self {
        Self {
            argv: argv.into(),
            worker: Mutex::new(None),
            idle: IDLE,
        }
    }

    pub(crate) fn argv(&self) -> &[String] {
        &self.argv
    }

    pub(crate) fn execute(
        &self,
        executor: &Arc<SandboxedExecutor>,
        grant: &Arc<PluginGrant>,
        frame: Vec<u8>,
        context: &ToolContext,
    ) -> ToolOutcome {
        let run = || {
            check_active(context)?;
            if !grant.is_enabled() {
                return Err(Failure::Disabled);
            }
            if frame.len() + 24 > INPUT_FRAME_LIMIT || frame.contains(&b'\n') {
                return Err(Failure::Invalid);
            }
            // Never queue a second action behind an in-flight one.
            let mut slot = self.worker.try_lock().map_err(|_| Failure::SessionBusy)?;
            let (reply, response) = mpsc::sync_channel(1);
            let request = Request {
                frame,
                context: context.clone(),
                reply,
            };
            if let Some(worker) = &mut *slot
                && !worker.thread.is_finished()
            {
                let send = worker.send.as_ref().ok_or(Failure::SessionBusy)?;
                match send.try_send(request) {
                    Ok(()) => return await_reply(&mut slot, response, context, grant),
                    Err(TrySendError::Full(_)) => return Err(Failure::SessionBusy),
                    Err(TrySendError::Disconnected(_)) => return Err(Failure::SessionLost),
                }
            }
            let permit = WorkerPermit::acquire()?;
            let executor = executor.clone();
            let worker_grant = grant.clone();
            let argv = self.argv.clone();
            let idle = self.idle;
            let (send, recv) = mpsc::sync_channel(1);
            send.try_send(request).map_err(|_| Failure::SessionLost)?;
            let thread = thread::Builder::new()
                .name("nexus-plugin-session".into())
                .spawn(move || {
                    let _permit = permit;
                    serve(&executor, &worker_grant, &argv, recv, idle);
                })
                .map_err(|_| Failure::Spawn)?;
            *slot = Some(Worker {
                send: Some(send),
                thread,
            });
            await_reply(&mut slot, response, context, grant)
        };
        SandboxedExecutor::outcome(run(), context)
    }
}

fn await_reply(
    slot: &mut Option<Worker>,
    response: Receiver<Reply>,
    context: &ToolContext,
    grant: &PluginGrant,
) -> Reply {
    loop {
        let revoked = !grant.is_enabled();
        let interrupted = check_active(context).err();
        if let Some(error) = if revoked {
            Some(Failure::SessionRevoked)
        } else {
            interrupted
        } {
            slot.as_mut().expect("worker exists").send.take();
            return Err(error);
        }
        match response.recv_timeout(TICK) {
            Ok(result) => {
                if !matches!(result, Ok(_) | Err(Failure::Exit(_, _))) {
                    slot.as_mut().expect("worker exists").send.take();
                }
                return result;
            }
            Err(RecvTimeoutError::Disconnected) => {
                slot.as_mut().expect("worker exists").send.take();
                return Err(Failure::SessionLost);
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

struct WorkerPermit;

impl WorkerPermit {
    fn acquire() -> Result<Self, Failure> {
        WORKERS
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_WORKERS).then_some(n + 1)
            })
            .map(|_| Self)
            .map_err(|_| Failure::SessionBusy)
    }
}

impl Drop for WorkerPermit {
    fn drop(&mut self) {
        WORKERS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn serve(
    executor: &SandboxedExecutor,
    grant: &PluginGrant,
    argv: &[String],
    requests: Receiver<Request>,
    idle: Duration,
) {
    let Ok(mut request) = requests.recv() else {
        return;
    };
    let mut process = match SessionProcess::start(executor, grant, argv, &request.context) {
        Ok(process) => process,
        Err(error) => {
            let _ = request.reply.send(Err(error));
            return;
        }
    };
    for id in 1_u64..=u64::from(u32::MAX) {
        // Revalidate external grants for each call, including reuse.
        let result = executor
            .check_grant(true)
            .and_then(|()| process.exchange(id, &request.frame, &request.context, grant));
        let keep = matches!(result, Ok(_) | Err(Failure::Exit(_, _)));
        if request.reply.send(result).is_err() || !keep {
            return;
        }
        let deadline = Instant::now() + idle;
        loop {
            if !grant.is_enabled() || Instant::now() >= deadline || !process.is_quiet() {
                return;
            }
            match requests
                .recv_timeout(TICK.min(deadline.saturating_duration_since(Instant::now())))
            {
                Ok(next) => {
                    request = next;
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

struct SessionProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: ChildStdout,
    _prepared: PreparedCommand,
    in_flight: bool,
}

impl SessionProcess {
    fn start(
        executor: &SandboxedExecutor,
        grant: &PluginGrant,
        argv: &[String],
        context: &ToolContext,
    ) -> Result<Self, Failure> {
        executor.check_grant(true)?;
        executor.probe().map_err(Failure::Unavailable)?;
        check_active(context)?;
        let args: Vec<_> = argv.iter().map(String::as_str).collect();
        let mut prepared = executor.prepare_command(&args, None, CommandMode::Session)?;
        prepared
            .command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = grant
            .while_enabled(|| {
                check_active(context)?;
                prepared.command.spawn().map_err(|_| Failure::Spawn)
            })
            .ok_or(Failure::Disabled)??;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        if !both_pipes_nonblocking(set_nonblocking(&stdin), set_nonblocking(&stdout)) {
            drop(stdin);
            abort_unreadable_pipes(&mut child, stdout, std::io::empty());
            return Err(Failure::Output);
        }
        Ok(Self {
            child,
            stdin: Some(stdin),
            stdout,
            _prepared: prepared,
            in_flight: false,
        })
    }

    fn is_quiet(&mut self) -> bool {
        self.stdout
            .read(&mut [0])
            .is_err_and(|error| would_wait(&error))
    }

    fn exchange(
        &mut self,
        id: u64,
        request: &[u8],
        context: &ToolContext,
        grant: &PluginGrant,
    ) -> Reply {
        let mut wire = format!("[{id},").into_bytes();
        wire.extend_from_slice(request);
        wire.extend_from_slice(b"]\n");
        let mut remaining = wire.as_slice();
        self.in_flight = true;
        let stdin = self.stdin.as_mut().expect("session stdin is live");
        let mut frame = Vec::new();
        let mut buffer = [0_u8; 4096];
        loop {
            check_active(context)?;
            if !grant.is_enabled() {
                return Err(Failure::SessionRevoked);
            }
            if !remaining.is_empty() {
                let write = grant
                    .while_enabled(|| {
                        check_active(context)?;
                        Ok(stdin.write(remaining))
                    })
                    .ok_or(Failure::SessionRevoked)??;
                match write {
                    Ok(n) if n > 0 => remaining = &remaining[n..],
                    Err(error) if would_wait(&error) => {}
                    _ => return Err(Failure::SessionLost),
                }
            }
            match self.stdout.read(&mut buffer) {
                Ok(0) => return Err(Failure::SessionLost),
                Ok(n) if frame.len() + n <= OUTPUT_FRAME_LIMIT => {
                    frame.extend_from_slice(&buffer[..n]);
                    if let Some(end) = buffer[..n].iter().position(|&b| b == b'\n') {
                        if end + 1 != n || !remaining.is_empty() {
                            return Err(Failure::SessionLost);
                        }
                        let result = decode(id, &frame);
                        self.in_flight = !matches!(result, Ok(_) | Err(Failure::Exit(_, _)));
                        return result;
                    }
                }
                Err(error) if would_wait(&error) => {}
                _ => return Err(Failure::SessionLost),
            }
            let mut fds = vec![rustix::event::PollFd::new(
                &self.stdout,
                rustix::event::PollFlags::IN,
            )];
            if !remaining.is_empty() {
                fds.push(rustix::event::PollFd::new(
                    &*stdin,
                    rustix::event::PollFlags::OUT,
                ));
            }
            let timeout = rustix::event::Timespec {
                tv_sec: 0,
                tv_nsec: TICK.subsec_nanos().into(),
            };
            if let Err(error) = rustix::event::poll(&mut fds, Some(&timeout))
                && error != rustix::io::Errno::INTR
            {
                return Err(Failure::SessionLost);
            }
        }
    }
}

impl Drop for SessionProcess {
    fn drop(&mut self) {
        // EOF lets the bridge close the MCP transport and lets Playwright
        // reap browsers that deliberately start their own process groups.
        drop(self.stdin.take());
        #[cfg(unix)]
        if self.in_flight {
            // Interrupt the bridge without killing the MCP child before the
            // bridge can close its transport.
            let _ = rustix::process::kill_process(
                rustix::process::Pid::from_child(&self.child),
                rustix::process::Signal::TERM,
            );
        }
        let deadline = Instant::now() + CLOSE_GRACE;
        while Instant::now() < deadline {
            let mut discarded = CapturedOutput::new(0);
            if drain_pipe(&mut self.stdout, &mut discarded).is_err() || discarded.eof {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        terminate_process_group(&mut self.child);
        // Keep the worker permit and private scratch until process and pipe
        // ownership are released, even if a descendant escaped the group.
        retain_child_until_reaped(&mut self.child, &mut self.stdout, &mut std::io::empty());
    }
}

fn would_wait(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
    )
}

fn decode(id: u64, frame: &[u8]) -> Reply {
    let (response_id, status, output): (u64, String, String) =
        serde_json::from_slice(frame).map_err(|_| Failure::SessionLost)?;
    if response_id != id || output.len() > 16 * 1024 {
        return Err(Failure::SessionLost);
    }
    match status.as_str() {
        "ok" => Ok((output, false)),
        "error" => Err(Failure::Exit(output, false)),
        "closed" => Err(Failure::SessionClosed(output)),
        _ => Err(Failure::SessionLost),
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use nexus_core::{ApprovedScope, CancellationToken};

    fn wait_closed(session: &PluginSession) {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if session
                .worker
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|worker| worker.thread.is_finished())
            {
                return;
            }
            assert!(Instant::now() < deadline, "worker did not close");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn timeout_or_bad_frame_retires_worker_and_idle_expiry_starts_fresh() {
        let probe = TEST_PROBE.lock().unwrap();
        let workspace = PluginScratch::new().unwrap();
        let executor = Arc::new(
            SandboxedExecutor::with_root(&workspace.0)
                .unwrap()
                .with_network_access(false),
        );
        let grant = Arc::new(PluginGrant::new(true));
        let mut session = PluginSession::new(vec![
            "/bin/sh".into(),
            "-c".into(),
            concat!(
                r#"while IFS= read -r line; do id=${line#?}; id=${id%%,*}; "#,
                r#"case "$line" in *hang*) /bin/sleep 30;; *bad*) id=999;; esac; "#,
                r#"printf '[%s,"ok","%s"]\n' "$id" "$TMPDIR"; done"#
            )
            .into(),
        ]);
        session.idle = Duration::from_millis(100);
        let invoke = |input: &str, duration: Duration| {
            let context = ToolContext::new(
                4096,
                duration,
                false,
                ApprovedScope::new("tool:plugin_fixture_json").unwrap(),
            )
            .unwrap()
            .with_control(CancellationToken::new(), Instant::now() + duration);
            session.execute(&executor, &grant, input.as_bytes().to_vec(), &context)
        };
        let normal = Duration::from_secs(3);
        let first = invoke("[[],{}]", normal);
        drop(probe);
        assert_eq!(first.status(), ExecutionStatus::Succeeded);
        wait_closed(&session);
        assert!(!Path::new(first.content()).exists());

        let second = invoke("[[],{}]", normal);
        assert_eq!(second.status(), ExecutionStatus::Succeeded);
        assert_ne!(first.content(), second.content());
        let timeout = invoke(r#"[[],{"query":"hang"}]"#, Duration::from_millis(160));
        assert_eq!(timeout.status(), ExecutionStatus::TimedOut);
        wait_closed(&session);
        assert!(!Path::new(second.content()).exists());

        let bad = invoke(r#"[[],{"query":"bad"}]"#, normal);
        assert_eq!(bad.status(), ExecutionStatus::Failed);
        assert!(bad.content().contains("state was lost"));
        wait_closed(&session);
        assert_eq!(
            invoke("[[],{}]", normal).status(),
            ExecutionStatus::Succeeded
        );
    }
}
