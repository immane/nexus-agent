#![forbid(unsafe_code)]

//! Real-tool wiring over the loopback API: with `--tools real` sessions,
//! the admitted `host_read` executes against the jailed root instead of a
//! double, while policy authorization and the approval flow stay unchanged.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::Value;

static ROOTS: AtomicUsize = AtomicUsize::new(0);

/// Isolated jail root with one readable fixture, removed on drop.
pub(super) struct FixtureRoot(pub(super) std::path::PathBuf);

impl FixtureRoot {
    pub(super) fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "nxa-server-real-tools-{}-{}",
            std::process::id(),
            ROOTS.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp root builds");
        std::fs::write(dir.join("a"), b"real-bytes-123").expect("fixture writes");
        Self(dir)
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn network_cli_override_is_reflected_in_effective_startup_settings() {
    let root = FixtureRoot::new();
    let base = root.0.join("offline.jsonc");
    std::fs::write(
        &base,
        r#"{"revision":1,"defaults":{"tools":{"network_access":false}}}"#,
    )
    .unwrap();
    for (flags, expected) in [
        (vec![], false),
        (vec!["--network", "enabled"], true),
        (vec!["--network", "disabled"], false),
    ] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_nxa-server"))
            .arg("--config")
            .arg(root.0.join("missing-user-config.json"))
            .arg("--base-config")
            .arg(&base)
            .arg("--print-effective-config")
            .args(flags)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let settings: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(settings["tools"]["network_access"], expected);
    }
}

fn address(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

pub(super) fn round_trip(port: u16, raw: &str) -> (u16, Value) {
    let mut stream = TcpStream::connect(address(port)).expect("loopback connects");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout sets");
    stream.write_all(raw.as_bytes()).expect("request writes");
    let mut body = Vec::new();
    stream.read_to_end(&mut body).expect("response reads");
    let text = String::from_utf8_lossy(&body);
    let (head, payload) = text.split_once("\r\n\r\n").expect("framed response");
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .expect("status line")
        .parse()
        .expect("numeric status");
    (status, serde_json::from_str(payload).expect("JSON body"))
}

pub(super) fn post(port: u16, path: &str, body: &str) -> (u16, Value) {
    round_trip(
        port,
        &format!(
            "POST {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\ncontent-length: {}\r\n\r\n{body}",
            "a".repeat(64),
            body.len()
        ),
    )
}

/// Starts the server with real jailed reads rooted at `root`.
fn spawn_real_tools(root: &std::path::Path) -> u16 {
    spawn_tools(nxa_server::ToolsMode::RealFiles {
        root: root.to_owned(),
    })
}

fn spawn_tools(mode: nxa_server::ToolsMode) -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("ephemeral port binds");
    let port = listener.local_addr().expect("port known").port();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("test executor builds");
    let mut server = nxa_server::Server::new(runtime.handle().clone());
    server.set_tools_mode(mode).expect("temp root binds");
    server
        .set_auth_token(&"a".repeat(64))
        .expect("test token valid");
    let server = std::sync::Arc::new(server);
    std::thread::spawn(move || {
        std::mem::forget(runtime);
        for stream in listener.incoming().flatten() {
            let server = std::sync::Arc::clone(&server);
            std::thread::spawn(move || server.handle_connection(stream));
        }
    });
    port
}

/// Waits for the terminal event, then returns exactly `wanted` tool
/// outcomes. Tool completion alone does not mean the run slot is idle.
pub(super) fn tool_outcomes(port: u16, session: &str, run: &str, wanted: usize) -> Vec<Value> {
    let mut stream = TcpStream::connect(address(port)).expect("loopback connects");
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .expect("timeout sets");
    stream
        .write_all(
            format!("GET /sessions/{session}/runs/{run}/events HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\n\r\n", "a".repeat(64))
                .as_bytes(),
        )
        .expect("SSE subscribes");
    let mut outcomes = Vec::new();
    let mut buffer = Vec::new();
    loop {
        let mut chunk = [0u8; 4096];
        let read = stream.read(&mut chunk).expect("stream reads");
        assert!(read > 0, "stream stays open until run-finished");
        buffer.extend_from_slice(&chunk[..read]);
        while let Some(end) = buffer
            .windows(2)
            .position(|window| window == b"\n\n")
            .map(|index| index + 2)
        {
            let frame = String::from_utf8_lossy(&buffer[..end]).into_owned();
            buffer.drain(..end);
            for line in frame.lines() {
                let Some(payload) = line.strip_prefix("data: ") else {
                    continue;
                };
                let event: Value = serde_json::from_str(payload).expect("event JSON");
                if event["kind"] == "tool-finished" {
                    outcomes.push(event["detail"]["outcome"].clone());
                }
                if event["kind"] == "run-finished" {
                    assert_eq!(outcomes.len(), wanted);
                    return outcomes;
                }
            }
        }
    }
}

#[test]
fn read_only_submission_denies_writes_and_is_part_of_submission_identity() {
    let port = spawn_tools(nxa_server::ToolsMode::Fakes);
    let (status, result) = post(port, "/sessions", "{}");
    assert_eq!(status, 201);
    let session = result["session"].as_str().unwrap();
    let runs = format!("/sessions/{session}/runs");
    assert_eq!(
        post(port, &runs, r#"{"input":"test","mode":"unexpected"}"#).0,
        400
    );
    let (status, result) = post(
        port,
        &runs,
        r#"{"input":"test","mode":"read_only","delivery":"queue","submission_id":"mode-test"}"#,
    );
    assert_eq!(status, 201, "{result}");
    let run = result["run"].as_str().unwrap();
    assert_eq!(
        post(
            port,
            &runs,
            r#"{"input":"test","mode":"auto","delivery":"queue","submission_id":"mode-test"}"#,
        )
        .0,
        409
    );
    let steer = serde_json::json!({"input":"test","mode":"auto","delivery":"steer","submission_id":"steer-mode","run":run});
    assert_eq!(post(port, &runs, &steer.to_string()).0, 409);
    let outcomes = tool_outcomes(port, session, run, 2);
    assert!(
        outcomes
            .iter()
            .any(|result| result["status"] == "Succeeded")
    );
    assert!(outcomes.iter().any(|result| {
        result["status"] == "Denied"
            && result["effect"] == "NotStarted"
            && result["content"]
                .as_str()
                .is_some_and(|text| text.contains("read-only"))
    }));
}

#[test]
fn admitted_reads_execute_against_the_jailed_root() {
    let root = FixtureRoot::new();
    let port = spawn_real_tools(&root.0);
    let (status, body) = post(port, "/sessions", "{}");
    assert_eq!(status, 201);
    let session = body["session"].as_str().expect("session token");

    let (status, body) = post(
        port,
        &format!("/sessions/{session}/runs"),
        r#"{"input":"read the fixture"}"#,
    );
    assert_eq!(status, 201, "submit accepted: {body}");
    let run = body["run"].as_str().expect("run id");

    // The scripted read call carries {"path":"a"}: the outcome content
    // must be the real file bytes, which no double could know. The
    // scripted write call carries path-only {"path":"b"}: under the real
    // writer's closed schema that is denied at admission, before any
    // approval or execution, so no file is created.
    let outcomes = tool_outcomes(port, session, run, 2);
    let read = outcomes
        .iter()
        .find(|outcome| outcome["status"] == "Succeeded")
        .expect("the admitted read succeeds");
    assert_eq!(read["effect"], "KnownNotApplied");
    assert_eq!(read["content"], "real-bytes-123");
    assert_eq!(read["truncated"], false);
    let denied = outcomes
        .iter()
        .find(|outcome| outcome["status"] == "Denied")
        .expect("the path-only write is denied at admission");
    assert_eq!(denied["effect"], "NotStarted");
    assert!(!root.0.join("b").exists(), "a denied write creates nothing");

    // Admission denied the write, so nothing parks on approval: the stop
    // turn completes the run and the slot accepts new work.
    let (status, body) = post(
        port,
        &format!("/sessions/{session}/runs"),
        r#"{"input":"second"}"#,
    );
    assert_eq!(status, 201, "the slot is free after completion: {body}");
}

#[test]
fn unreadable_roots_are_rejected_before_serving() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_time()
        .build()
        .expect("test executor builds");
    let mut server = nxa_server::Server::new(runtime.handle().clone());
    assert!(
        server
            .set_tools_mode(nxa_server::ToolsMode::RealFiles {
                root: std::path::PathBuf::from("/nonexistent-nxa-tools-root-9f3a"),
            })
            .is_err(),
        "missing roots never reach session wiring"
    );
    let file = std::env::temp_dir().join(format!("nxa-server-root-file-{}", std::process::id()));
    std::fs::write(&file, b"x").expect("probe file writes");
    assert!(
        server
            .set_tools_mode(nxa_server::ToolsMode::RealFiles { root: file.clone() })
            .is_err(),
        "files are not roots"
    );
    let _ = std::fs::remove_file(&file);
}

#[test]
fn configured_tool_bounds_execute_in_strict_and_development_sessions() {
    for development in [false, true] {
        let root = FixtureRoot::new();
        std::fs::write(root.0.join("a"), "prefix needle\n").unwrap();
        std::fs::write(root.0.join("b"), "prefix needle\n").unwrap();
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let mock = std::thread::spawn(move || {
            for turn in 0..2 {
                let deadline = std::time::Instant::now() + Duration::from_secs(15);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error)
                            if error.kind() == std::io::ErrorKind::WouldBlock
                                && std::time::Instant::now() < deadline =>
                        {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("mock accept failed: {error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut head = Vec::new();
                let mut byte = [0];
                while !head.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    head.push(byte[0]);
                }
                let head = String::from_utf8(head).unwrap();
                let length: usize = head
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|value| value.trim().parse().unwrap())
                    })
                    .unwrap_or(0);
                stream.read_exact(&mut vec![0; length]).unwrap();
                let body = if turn == 0 {
                    r#"{"choices":[{"message":{"role":"assistant","tool_calls":[{"id":"list","type":"function","function":{"name":"host_list","arguments":"{\"path\":\".\"}"}},{"id":"search","type":"function","function":{"name":"host_search","arguments":"{\"path\":\".\",\"query\":\"needle\"}"}}]},"finish_reason":"tool_calls"}]}"#
                } else {
                    r#"{"choices":[{"message":{"role":"assistant","content":"done"},"finish_reason":"stop"}]}"#
                };
                write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let executor = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .unwrap();
        let mut server = nxa_server::Server::new(executor.handle().clone());
        server
            .set_limits(nxa_core::Limits {
                run_duration: Duration::from_secs(5),
                per_tool_timeout: Duration::from_secs(3),
                ..nxa_core::Limits::m0_test()
            })
            .unwrap();
        let mut config = nxa_config::UserConfig::default_config();
        config
            .add_provider(
                nxa_config::ProviderProfile::new_with_protocol(
                    "mock",
                    "Mock",
                    nxa_config::AdapterKind::Direct,
                    nxa_config::ProtocolKind::ChatCompletions,
                    Some(endpoint),
                    nxa_config::CredentialRef::env_var("PATH").unwrap(),
                    "mock-model",
                )
                .unwrap(),
            )
            .unwrap();
        server.set_config(config, None);
        server
            .set_tools_settings(&nxa_config::ToolsSettings {
                list_entry_limit: 1,
                search_file_bytes: 4,
                ..nxa_config::ToolsSettings::default()
            })
            .unwrap();
        server
            .set_tools_mode(if development {
                nxa_server::ToolsMode::Development {
                    root: root.0.clone(),
                }
            } else {
                nxa_server::ToolsMode::RealFiles {
                    root: root.0.clone(),
                }
            })
            .unwrap();
        server.set_auth_token(&"a".repeat(64)).unwrap();
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::sync::Arc::new(server);
        std::thread::spawn(move || {
            std::mem::forget(executor);
            for stream in listener.incoming().flatten() {
                let server = std::sync::Arc::clone(&server);
                std::thread::spawn(move || server.handle_connection(stream));
            }
        });
        let (status, body) = post(port, "/sessions", r#"{"provider":"mock"}"#);
        assert_eq!(status, 201, "{body}");
        let token = body["session"].as_str().unwrap();
        let (status, body) = post(
            port,
            &format!("/sessions/{token}/runs"),
            r#"{"input":"inspect files"}"#,
        );
        assert_eq!(status, 201, "{body}");
        let outcomes = tool_outcomes(port, token, body["run"].as_str().unwrap(), 2);
        mock.join().unwrap();
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes.iter().all(|outcome| outcome["truncated"] == true));
        assert!(outcomes.iter().any(|outcome| outcome["content"] == ""));
        assert!(
            outcomes
                .iter()
                .any(|outcome| outcome["content"].as_str().unwrap().lines().count() == 1)
        );
    }
}

#[test]
fn exploration_runs_through_normal_tool_pairing_and_only_sees_project_reads() {
    exploration_delivery_fixture(false);
}

#[test]
fn exploration_queue_wakes_idle_session_with_typed_tool_free_follow_up() {
    exploration_delivery_fixture(true);
}

fn exploration_delivery_fixture(queue: bool) {
    use nxa_config::{AdapterKind, CredentialRef, ModelEntry, ProviderProfile, UserConfig};
    use serde_json::json;
    use std::io::BufRead;

    let root = FixtureRoot::new();
    let upstream = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    upstream.set_nonblocking(true).unwrap();
    let endpoint = format!("http://{}/v1", upstream.local_addr().unwrap());
    let mock = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut parent_turn = 0;
        let mut child_turn = 0;
        let tool = |name: &str, id: &str, args: Value| {
            json!({"choices":[{"message":{"role":"assistant","tool_calls":[
                {"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}}
            ]},"finish_reason":"tool_calls"}]})
        };
        let answer = |text| json!({"choices":[{"message":{"role":"assistant","content":text},"finish_reason":"stop"}]});
        for _ in 0..6 {
            let mut socket = loop {
                match upstream.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("fixture accept failed: {error}"),
                }
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut input = std::io::BufReader::new(&mut socket);
            let mut length = None;
            loop {
                let mut line = String::new();
                assert_ne!(input.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = Some(value.trim().parse().unwrap());
                }
            }
            let mut bytes = vec![0; length.unwrap()];
            input.read_exact(&mut bytes).unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            let messages = request["messages"].as_array().unwrap();
            let last = &messages.last().unwrap()["content"];
            let body = if request["model"] == "child-model" {
                assert!(request.get("reasoning_effort").is_none());
                let mut names = request["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|tool| tool["function"]["name"].as_str().unwrap())
                    .collect::<Vec<_>>();
                names.sort_unstable();
                assert_eq!(names, ["host_list", "host_read", "host_search"]);
                assert!(
                    messages
                        .iter()
                        .all(|message| message["content"] != "parent transcript")
                );
                child_turn += 1;
                if child_turn == 1 {
                    assert!(messages.iter().any(|message| {
                        message["role"] == "system"
                            && message["content"].as_str().is_some_and(|text| {
                                text.contains("follow its requested output format")
                                    && text.contains("answer directly without using tools")
                            })
                    }));
                    assert_eq!(last, "read fixture file");
                    tool("host_read", "read", json!({"path":"a"}))
                } else {
                    assert_eq!(last, "real-bytes-123");
                    answer("fixture confirmed")
                }
            } else {
                assert_eq!(request["model"], "parent-model");
                parent_turn += 1;
                match parent_turn {
                    1 => {
                        let start = request["tools"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|tool| tool["function"]["name"] == "delegate_start")
                            .unwrap();
                        let description = start["function"]["description"].as_str().unwrap();
                        assert!(description.contains("Omit thinking"));
                        assert!(description.contains("Set delivery to await"));
                        tool(
                            "delegate_start",
                            "unsupported",
                            json!({"role":"explore","task":"must not start","model":"child","thinking":"off"}),
                        )
                    }
                    2 => {
                        assert_eq!(
                            last,
                            "Selected endpoint does not support explicit thinking. Omit thinking to inherit settings if acceptable."
                        );
                        tool(
                            "delegate_start",
                            "start",
                            json!({"role":"explore","task":"read fixture file","model":"child","delivery":if queue { "queue" } else { "await" }}),
                        )
                    }
                    3 => {
                        let result: Value = serde_json::from_str(last.as_str().unwrap()).unwrap();
                        assert_eq!(result["status"], "accepted");
                        if queue {
                            answer("parent done")
                        } else {
                            tool(
                                "delegate_await",
                                "await",
                                json!({"job_id":result["job_id"]}),
                            )
                        }
                    }
                    4 => {
                        let content = last.as_str().unwrap();
                        if queue {
                            let content = content.split_once('\n').unwrap().1;
                            let result: Value = serde_json::from_str(content).unwrap();
                            assert_eq!(result["status"], "completed");
                            assert_eq!(result["kind"], "background_child_completion");
                            assert_eq!(result["untrusted_text"], "fixture confirmed");
                            assert_eq!(result["follow_up"], true);
                            assert!(request.get("tools").is_none());
                            assert_eq!(messages.last().unwrap()["role"], "user");
                        } else {
                            let result: Value = serde_json::from_str(content).unwrap();
                            assert_eq!(result["status"], "completed");
                            assert_eq!(result["text"], "fixture confirmed");
                        }
                        answer("done")
                    }
                    _ => panic!("unexpected parent turn"),
                }
            };
            let body = body.to_string();
            write!(socket, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
        assert_eq!((parent_turn, child_turn), (4, 2));
    });

    let executor = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()
        .unwrap();
    let mut server = nxa_server::Server::new(executor.handle().clone());
    let mut config = UserConfig::default_config();
    config
        .add_provider(
            ProviderProfile::new(
                "mock",
                "Mock",
                AdapterKind::Direct,
                Some(endpoint),
                CredentialRef::stored("mock").unwrap(),
                "parent-model",
            )
            .unwrap(),
        )
        .unwrap();
    for (id, name) in [("parent", "parent-model"), ("child", "child-model")] {
        config
            .add_model(ModelEntry::new(id, "mock", name).unwrap())
            .unwrap();
    }
    let private = FixtureRoot::new();
    nxa_config::store_stored_credential_at(
        &private.0.join("credentials.json"),
        "mock",
        "fixture-token",
    )
    .unwrap();
    server.set_config(config, Some(private.0.join("config.json")));
    server
        .set_limits(nxa_core::Limits {
            run_duration: Duration::from_secs(8),
            per_tool_timeout: Duration::from_secs(5),
            ..nxa_core::Limits::m0_test()
        })
        .unwrap();
    server
        .set_server_settings(&nxa_config::ServerSettings {
            exploration_models: vec!["child".into()],
            ..Default::default()
        })
        .unwrap();
    server
        .set_tools_mode(nxa_server::ToolsMode::Development {
            root: root.0.clone(),
        })
        .unwrap();
    server.set_auth_token(&"a".repeat(64)).unwrap();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::sync::Arc::new(server);
    let web = std::thread::spawn(move || {
        for _ in 0..if queue { 5 } else { 6 } {
            server.handle_connection(listener.accept().unwrap().0);
        }
    });
    let (status, session) = post(
        port,
        "/sessions",
        r#"{"provider":"mock","model":"parent","project":"default"}"#,
    );
    assert_eq!(status, 201, "{session}");
    let session = session["session"].as_str().unwrap();
    let (status, run) = post(
        port,
        &format!("/sessions/{session}/runs"),
        r#"{"input":"parent transcript"}"#,
    );
    assert_eq!(status, 201, "{run}");
    let parent = run["run"].as_str().unwrap();
    let wanted = if queue { 2 } else { 3 };
    let outcomes = tool_outcomes(port, session, parent, wanted);
    assert_eq!(outcomes.len(), wanted);
    mock.join().unwrap();
    if !queue {
        let accepted: Value =
            serde_json::from_str(outcomes[1]["content"].as_str().unwrap()).unwrap();
        let job = accepted["job_id"].as_str().unwrap();
        let get_preview = |run, token: &str| {
            round_trip(
                port,
                &format!(
                    "GET /sessions/{session}/runs/{run}/helpers/{job} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {token}\r\n\r\n",
                ),
            )
        };
        assert_eq!(get_preview(parent, &"b".repeat(64)).0, 401);
        assert_eq!(get_preview("unrelated-run", &"a".repeat(64)).0, 404);
        let (status, preview) = get_preview(parent, &"a".repeat(64));
        assert_eq!(status, 200, "{preview}");
        assert_eq!(preview["status"], "completed");
        assert_eq!(preview["text"], "fixture confirmed");
        assert_eq!(preview["truncated"], false);
    }
    if queue {
        let (status, inbox) = round_trip(
            port,
            &format!(
                "GET /sessions/{session}/inbox HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\n\r\n",
                "a".repeat(64),
            ),
        );
        assert_eq!(status, 200);
        let recent = inbox["recent"].as_array().unwrap();
        let follow_up = recent
            .iter()
            .find(|item| item["kind"] == "child-completion")
            .unwrap();
        assert_eq!(follow_up["parent_run"], parent);
        assert!(follow_up.get("input").is_none());
        assert_eq!(follow_up["text"], "fixture confirmed");
        tool_outcomes(port, session, follow_up["run"].as_str().unwrap(), 0);
    }
    web.join().unwrap();
}

#[test]
fn delegation_can_be_turned_off_for_one_session() {
    use nxa_config::{AdapterKind, CredentialRef, ModelEntry, ProviderProfile, UserConfig};
    use serde_json::json;
    use std::io::BufRead;

    let root = FixtureRoot::new();
    let upstream = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let endpoint = format!("http://{}/v1", upstream.local_addr().unwrap());
    let mock = std::thread::spawn(move || {
        let (mut socket, _) = upstream.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut input = std::io::BufReader::new(&mut socket);
        let mut length = None;
        loop {
            let mut line = String::new();
            assert_ne!(input.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = Some(value.trim().parse().unwrap());
            }
        }
        let mut bytes = vec![0; length.unwrap()];
        input.read_exact(&mut bytes).unwrap();
        let request: Value = serde_json::from_slice(&bytes).unwrap();
        let offered = request["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|tool| {
                tool["function"]["name"]
                    .as_str()
                    .is_some_and(|name| name.starts_with("delegate_"))
            });
        assert!(
            !offered,
            "a disabled session must not offer delegation tools"
        );
        let body = json!({"choices":[{"message":{"role":"assistant","content":"done"},"finish_reason":"stop"}]})
            .to_string();
        write!(socket, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
    });

    let executor = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()
        .unwrap();
    let mut server = nxa_server::Server::new(executor.handle().clone());
    let mut config = UserConfig::default_config();
    config
        .add_provider(
            ProviderProfile::new(
                "mock",
                "Mock",
                AdapterKind::Direct,
                Some(endpoint),
                CredentialRef::stored("mock").unwrap(),
                "parent-model",
            )
            .unwrap(),
        )
        .unwrap();
    config
        .add_model(ModelEntry::new("parent", "mock", "parent-model").unwrap())
        .unwrap();
    let private = FixtureRoot::new();
    nxa_config::store_stored_credential_at(
        &private.0.join("credentials.json"),
        "mock",
        "fixture-token",
    )
    .unwrap();
    server.set_config(config, Some(private.0.join("config.json")));
    server
        .set_tools_mode(nxa_server::ToolsMode::Development {
            root: root.0.clone(),
        })
        .unwrap();
    server.set_auth_token(&"a".repeat(64)).unwrap();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::sync::Arc::new(server);
    let web = std::thread::spawn(move || {
        for _ in 0..5 {
            server.handle_connection(listener.accept().unwrap().0);
        }
    });
    let (status, eligible) = post(
        port,
        "/sessions",
        r#"{"provider":"mock","model":"parent","project":"default"}"#,
    );
    assert_eq!(status, 201, "{eligible}");
    assert_eq!(eligible["delegation"], true);
    let (status, invalid) = post(
        port,
        "/sessions",
        r#"{"provider":"mock","model":"parent","project":"default","delegation":"no"}"#,
    );
    assert_eq!(status, 400, "{invalid}");
    let (status, session) = post(
        port,
        "/sessions",
        r#"{"provider":"mock","model":"parent","project":"default","delegation":false}"#,
    );
    assert_eq!(status, 201, "{session}");
    assert_eq!(session["delegation"], false);
    let session = session["session"].as_str().unwrap();
    let (status, run) = post(
        port,
        &format!("/sessions/{session}/runs"),
        r#"{"input":"no helpers"}"#,
    );
    assert_eq!(status, 201, "{run}");
    tool_outcomes(port, session, run["run"].as_str().unwrap(), 0);
    mock.join().unwrap();
    web.join().unwrap();
}

#[test]
fn propose_returns_a_verified_exact_replacement_without_touching_the_file() {
    proposal_fixture(true);
}

#[test]
fn propose_rejects_an_old_text_that_no_longer_matches() {
    proposal_fixture(false);
}

fn proposal_fixture(matches: bool) {
    use nxa_config::{AdapterKind, CredentialRef, ModelEntry, ProviderProfile, UserConfig};
    use serde_json::json;
    use std::io::BufRead;

    let root = FixtureRoot::new();
    std::fs::write(root.0.join("a"), "real-bytes-123").unwrap();
    let upstream = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    upstream.set_nonblocking(true).unwrap();
    let endpoint = format!("http://{}/v1", upstream.local_addr().unwrap());
    let mock = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut parent_turn = 0;
        let mut child_turn = 0;
        let mut job_id = String::new();
        for _ in 0..4 {
            let mut socket = loop {
                match upstream.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("fixture accept failed: {error}"),
                }
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut input = std::io::BufReader::new(&mut socket);
            let mut length = None;
            loop {
                let mut line = String::new();
                assert_ne!(input.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = Some(value.trim().parse().unwrap());
                }
            }
            let mut bytes = vec![0; length.unwrap()];
            input.read_exact(&mut bytes).unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            let messages = request["messages"].as_array().unwrap();
            let last = &messages.last().unwrap()["content"];
            let body = if request["model"] == "child-model" {
                assert_eq!(child_turn, 0);
                child_turn += 1;
                let old = if matches { "real-bytes" } else { "absent" };
                assert!(request.get("tools").is_some());
                json!({"choices":[{"message":{"role":"assistant","content":
                    json!({"path":"a","old_text":old,"new_text":"changed-bytes"}).to_string()
                },"finish_reason":"stop"}]})
            } else {
                parent_turn += 1;
                match parent_turn {
                    1 => json!({"choices":[{"message":{"role":"assistant","tool_calls":[
                        {"id":"start","type":"function","function":{"name":"delegate_start","arguments":
                            json!({"role":"propose","task":"suggest a replacement","model":"child","delivery":"await"}).to_string()}}
                    ]},"finish_reason":"tool_calls"}]}),
                    2 => {
                        let started: Value = serde_json::from_str(last.as_str().unwrap()).unwrap();
                        assert_eq!(started["status"], "accepted");
                        job_id = started["job_id"].as_str().unwrap().to_owned();
                        json!({"choices":[{"message":{"role":"assistant","tool_calls":[
                            {"id":"await","type":"function","function":{"name":"delegate_await","arguments":
                                json!({"job_id":started["job_id"]}).to_string()}}
                        ]},"finish_reason":"tool_calls"}]})
                    }
                    3 => {
                        if matches {
                            let result: Value =
                                serde_json::from_str(last.as_str().unwrap()).unwrap();
                            assert_eq!(result["job_id"], job_id);
                            assert_eq!(result["status"], "completed");
                            assert_eq!(result["proposal"]["path"], "a");
                            assert_eq!(result["proposal"]["new_text"], "changed-bytes");
                        } else {
                            assert!(
                                last.as_str().unwrap().contains("stale"),
                                "unexpected await content: {last}"
                            );
                        }
                        json!({"choices":[{"message":{"role":"assistant","content":"done"},"finish_reason":"stop"}]})
                    }
                    _ => panic!("unexpected parent turn"),
                }
            };
            let body = body.to_string();
            write!(socket, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
        assert_eq!((parent_turn, child_turn), (3, 1));
    });

    let executor = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()
        .unwrap();
    let mut server = nxa_server::Server::new(executor.handle().clone());
    let mut config = UserConfig::default_config();
    config
        .add_provider(
            ProviderProfile::new(
                "mock",
                "Mock",
                AdapterKind::Direct,
                Some(endpoint),
                CredentialRef::stored("mock").unwrap(),
                "parent-model",
            )
            .unwrap(),
        )
        .unwrap();
    for (id, name) in [("parent", "parent-model"), ("child", "child-model")] {
        config
            .add_model(ModelEntry::new(id, "mock", name).unwrap())
            .unwrap();
    }
    let private = FixtureRoot::new();
    nxa_config::store_stored_credential_at(
        &private.0.join("credentials.json"),
        "mock",
        "fixture-token",
    )
    .unwrap();
    server.set_config(config, Some(private.0.join("config.json")));
    server
        .set_limits(nxa_core::Limits {
            run_duration: Duration::from_secs(8),
            per_tool_timeout: Duration::from_secs(5),
            ..nxa_core::Limits::m0_test()
        })
        .unwrap();
    server
        .set_server_settings(&nxa_config::ServerSettings {
            exploration_models: vec!["child".into()],
            ..Default::default()
        })
        .unwrap();
    server
        .set_tools_mode(nxa_server::ToolsMode::Development {
            root: root.0.clone(),
        })
        .unwrap();
    server.set_auth_token(&"a".repeat(64)).unwrap();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::sync::Arc::new(server);
    let web = std::thread::spawn(move || {
        for _ in 0..3 {
            server.handle_connection(listener.accept().unwrap().0);
        }
    });
    let (status, session) = post(
        port,
        "/sessions",
        r#"{"provider":"mock","model":"parent","project":"default"}"#,
    );
    assert_eq!(status, 201, "{session}");
    let session = session["session"].as_str().unwrap();
    let (status, run) = post(
        port,
        &format!("/sessions/{session}/runs"),
        r#"{"input":"propose a change"}"#,
    );
    assert_eq!(status, 201, "{run}");
    let outcomes = tool_outcomes(port, session, run["run"].as_str().unwrap(), 2);
    if matches {
        let awaited: Value =
            serde_json::from_str(outcomes[1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(awaited["status"], "completed");
        assert_eq!(awaited["proposal"]["old_text"], "real-bytes");
    } else {
        assert_eq!(outcomes[1]["status"], "Failed");
        assert!(outcomes[1]["content"].as_str().unwrap().contains("stale"));
    }
    assert_eq!(
        std::fs::read_to_string(root.0.join("a")).unwrap(),
        "real-bytes-123"
    );
    mock.join().unwrap();
    web.join().unwrap();
}
