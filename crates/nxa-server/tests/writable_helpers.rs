//! Gated loopback provider workflow. No service, credentials, or sleep.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use nxa_config::{AdapterKind, CredentialRef, ModelEntry, ProviderProfile, UserConfig};
use nxa_server::{Server, ToolsMode};
use serde_json::{Value, json};

use super::tools_real::{FixtureRoot, post, round_trip, tool_outcomes};

const WAIT: Duration = Duration::from_secs(10);

struct Listener {
    port: u16,
    worker: Option<thread::JoinHandle<()>>,
    stop: mpsc::Sender<()>,
}

impl Listener {
    fn start(handler: impl Fn(TcpStream) + Send + Sync + 'static) -> Self {
        let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = socket.local_addr().unwrap().port();
        let (stop, ending) = mpsc::channel();
        let handler = Arc::new(handler);
        let worker = thread::spawn(move || {
            for stream in socket.incoming() {
                if ending.try_recv().is_ok() {
                    break;
                }
                let handler = handler.clone();
                thread::spawn(move || handler(stream.unwrap()));
            }
        });
        Self {
            port,
            worker: Some(worker),
            stop,
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        let _ = self.worker.take().unwrap().join();
    }
}

struct Request(TcpStream, Value);

impl Request {
    fn read(mut stream: TcpStream) -> Self {
        stream.set_read_timeout(Some(WAIT)).unwrap();
        let mut input = BufReader::new(&mut stream);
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
        let request = serde_json::from_slice(&bytes).unwrap();
        Self(stream, request)
    }

    fn model(&self) -> &str {
        self.1["model"].as_str().unwrap()
    }

    fn last(&self) -> &str {
        self.1["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap()
    }

    fn tool_output(&self, name: &str) -> Value {
        serde_json::from_str(self.last()).unwrap_or_else(|_| panic!("{name}: {}", self.last()))
    }

    fn offers_edits(&self) -> bool {
        self.1["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["function"]["name"] == "delegate_start")
            .and_then(|tool| tool["function"]["parameters"]["properties"].get("files"))
            .is_some()
    }

    fn send(mut self, status: u16, body: Value) {
        let data = body.to_string();
        write!(self.0, "HTTP/1.1 {status} Fixture\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{data}", data.len()).unwrap();
    }

    fn calls(self, tools: Vec<Value>) {
        self.send(200, json!({"choices":[{"message":{"role":"assistant","tool_calls":tools},"finish_reason":"tool_calls"}],
            "usage":{"prompt_tokens":10,"completion_tokens":3}}));
    }

    fn answer(self) {
        self.send(200, json!({"choices":[{"message":{"role":"assistant","content":"done"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":10,"completion_tokens":3}}));
    }
}

fn call(id: &str, tool: &str, args: Value) -> Value {
    json!({"id":id,"type":"function","function":{"name":tool,"arguments":args.to_string()}})
}

fn start(id: &str, model: &str, files: &[&str]) -> Value {
    call(
        id,
        "delegate_start",
        json!({"role":"edit","task":id,"model":model,"files":files}),
    )
}

fn patch(id: &str, path: &str, old: &str, new: &str) -> Value {
    call(
        id,
        "host_patch",
        json!({"path":path,"old_text":old,"new_text":new}),
    )
}

struct Fixture {
    web: Listener,
    upstream: Receiver<Request>,
    _mock: Listener,
    _executor: tokio::runtime::Runtime,
    root: FixtureRoot,
    _private: FixtureRoot,
}

impl Fixture {
    fn new(strict: bool, max_output: usize) -> Self {
        let root = FixtureRoot::new();
        let private = FixtureRoot::new();
        let (reports, upstream) = mpsc::channel();
        let mock = Listener::start(move |socket| {
            reports.send(Request::read(socket)).unwrap();
        });
        let executor = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .unwrap();
        let mut server = Server::new(executor.handle().clone());
        let mut config = UserConfig::default_config();
        config
            .add_provider(
                ProviderProfile::new(
                    "mock",
                    "Mock",
                    AdapterKind::Direct,
                    Some(format!("http://127.0.0.1:{}/v1", mock.port)),
                    CredentialRef::stored("mock").unwrap(),
                    "parent",
                )
                .unwrap(),
            )
            .unwrap();
        for id in ["parent", "front", "back"] {
            config
                .add_model(ModelEntry::new(id, "mock", id).unwrap())
                .unwrap();
        }
        nxa_config::store_stored_credential_at(
            &private.0.join("credentials.json"),
            "mock",
            "fixture",
        )
        .unwrap();
        server.set_config(config, Some(private.0.join("config.json")));
        server
            .set_limits(nxa_core::Limits {
                max_tool_output_bytes: max_output,
                ..nxa_core::Limits::m0_test()
            })
            .unwrap();
        server
            .set_server_settings(&nxa_config::ServerSettings {
                exploration_models: vec!["front".into(), "back".into()],
                ..Default::default()
            })
            .unwrap();
        server
            .set_tools_mode(if strict {
                ToolsMode::RealFiles {
                    root: root.0.clone(),
                }
            } else {
                ToolsMode::Development {
                    root: root.0.clone(),
                }
            })
            .unwrap();
        server.set_auth_token(&"a".repeat(64)).unwrap();
        let server = Arc::new(server);
        let web = Listener::start(move |socket| server.handle_connection(socket));
        Self {
            web,
            upstream,
            _mock: mock,
            _executor: executor,
            root,
            _private: private,
        }
    }

    fn request(&self) -> Request {
        self.upstream.recv_timeout(WAIT).expect("provider request")
    }

    fn post(&self, path: &str, value: Value) -> (u16, Value) {
        post(self.web.port, path, &value.to_string())
    }

    fn get(&self, path: &str, token: char) -> (u16, Value) {
        round_trip(
            self.web.port,
            &format!(
                "GET {path} HTTP/1.1\r\nhost: 127.0.0.1:{}\r\nauthorization: Bearer {}\r\n\r\n",
                self.web.port,
                token.to_string().repeat(64),
            ),
        )
    }

    fn session(&self, project: bool, delegation: bool, writable: bool) -> String {
        let mut body = json!({"provider":"mock","model":"parent","delegation":delegation});
        if project {
            body["project"] = json!("default");
        }
        let (status, response) = self.post("/sessions", body);
        assert_eq!(status, 201, "{response}");
        assert_eq!(response["writable_helpers"], writable);
        response["session"].as_str().unwrap().into()
    }

    fn submit(&self, session: &str, body: Value) -> String {
        let (status, response) = self.post(&format!("/sessions/{session}/runs"), body);
        assert_eq!(status, 201, "{response}");
        response["run"].as_str().unwrap().into()
    }

    fn drain(&self, session: &str, run: &str, count: usize) -> Vec<Value> {
        tool_outcomes(self.web.port, session, run, count)
    }
}

#[test]
fn writable_helpers_are_opt_in_per_submission_and_checked_on_queue() {
    let f = Fixture::new(false, 8192);
    let session = f.session(true, true, true);
    let runs = format!("/sessions/{session}/runs");
    for (body, status) in [
        (json!({"input":"task","allow_helper_edits":"true"}), 400),
        (
            json!({"input":"task","mode":"read_only","allow_helper_edits":true}),
            409,
        ),
        (
            json!({"input":"task","delivery":"steer","run":"r1","submission_id":"steer","allow_helper_edits":true}),
            409,
        ),
    ] {
        assert_eq!(f.post(&runs, body).0, status);
    }
    for ineligible in [f.session(true, false, false), f.session(false, true, false)] {
        assert_eq!(
            f.post(
                &format!("/sessions/{ineligible}/runs"),
                json!({"input":"task","allow_helper_edits":true})
            )
            .0,
            409
        );
    }
    let run = f.submit(&session, json!({"input":"old client"}));
    let request = f.request();
    assert!(!request.offers_edits());
    request.calls(vec![start("forged", "front", &["a"])]);
    let next = f.request();
    assert_eq!(next.model(), "parent");
    assert!(
        next.last().contains("invalid tool arguments"),
        "{}",
        next.last()
    );
    let waiting =
        json!({"input":"next","delivery":"queue","submission_id":"once","allow_helper_edits":true});
    assert_eq!(f.post(&runs, waiting.clone()).0, 202);
    assert_eq!(f.post(&runs, waiting.clone()).0, 202);
    let mut changed = waiting;
    changed["allow_helper_edits"] = json!(false);
    assert_eq!(f.post(&runs, changed).0, 409);
    let (_, inbox) = f.get(&format!("/sessions/{session}/inbox"), 'a');
    assert_eq!(inbox["items"][0]["allow_helper_edits"], true);
    next.answer();
    f.drain(&session, &run, 1);
    let queued = f.request();
    assert!(queued.offers_edits());
    queued.answer();

    let strict = Fixture::new(true, 8192);
    let session = strict.session(true, true, false);
    assert_eq!(
        strict
            .post(
                &format!("/sessions/{session}/runs"),
                json!({"input":"task","allow_helper_edits":true})
            )
            .0,
        409
    );
}

#[test]
fn writable_helpers_edit_front_and_back_collect_partial_receipts_and_parent_runs_tests() {
    let f = Fixture::new(false, 8192);
    let write = |path, text| std::fs::write(f.root.0.join(path), text).unwrap();
    write("frontend.txt", "before\n");
    write("backend.txt", "before\n");
    write("integration.sh", "#!/bin/sh\nexit 99\n");
    let session = f.session(true, true, true);
    let other = f.session(true, true, true);
    let started = Instant::now();
    let run = f.submit(
        &session,
        json!({"input":"parallel fixture","allow_helper_edits":true}),
    );
    let request = f.request();
    assert!(request.offers_edits());
    request.calls(vec![
        start("frontend", "front", &["frontend.txt"]),
        start("backend", "back", &["backend.txt"]),
        start("overlap", "front", &["integration.sh", "backend.txt"]),
        patch(
            "reserved",
            "frontend.txt",
            "before",
            "parent must not write",
        ),
        patch(
            "prepare-tests",
            "integration.sh",
            "exit 99",
            "set -eu\n[ \"$(cat frontend.txt)\" = frontend ]\n[ \"$(cat backend.txt)\" = backend ]",
        ),
    ]);
    let mut requests = [f.request(), f.request(), f.request()];
    requests.sort_by(|a, b| a.model().cmp(b.model()));
    let [back, front, parent] = requests;
    assert_eq!(
        [back.model(), front.model(), parent.model()],
        ["back", "front", "parent"]
    );
    for helper in [&back, &front] {
        let names: Vec<_> = helper.1["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            ["host_read", "host_list", "host_search", "host_patch"]
        );
    }
    let results = parent.1["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["role"] == "tool")
        .map(|row| row["content"].as_str().unwrap())
        .collect::<Vec<_>>();
    let front_job = serde_json::from_str::<Value>(results[0]).unwrap()["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let back_job = serde_json::from_str::<Value>(results[1]).unwrap()["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(results[2].contains("active mutation or Helper reservation"));
    assert!(results[3].contains("active mutation or Helper reservation"));
    assert!(results[4].contains("patched file"));
    let live = format!("/sessions/{session}/runs/{run}/helpers/{front_job}");
    assert_eq!(f.get(&live, 'a').1["edits"][0]["last_outcome"], "not-run");
    assert_eq!(f.get(&live, 'b').0, 401);
    assert_eq!(
        f.get(
            &format!("/sessions/{other}/runs/{run}/helpers/{front_job}"),
            'a'
        )
        .0,
        404
    );

    let other_run = f.submit(&other, json!({"input":"independent session"}));
    let other_request = f.request();
    assert!(!other_request.offers_edits());
    other_request.calls(vec![call(
        "cross-session",
        "host_write",
        json!({"path":"backend.txt","content":"do not write"}),
    )]);
    let other_done = f.request();
    assert!(
        other_done
            .last()
            .contains("active mutation or Helper reservation")
    );
    other_done.answer();
    f.drain(&other, &other_run, 1);

    front.calls(vec![
        call(
            "forged-write",
            "host_write",
            json!({"path":"frontend.txt","content":"do not write"}),
        ),
        call("forged-exec", "host_exec", json!({"argv":["/bin/false"]})),
        start("forged-nested", "back", &["backend.txt"]),
        patch("out-of-scope", "backend.txt", "before", "not mine"),
        patch("front", "frontend.txt", "before", "frontend"),
        patch("stale", "frontend.txt", "before", "must not apply"),
    ]);
    back.calls(vec![patch("back", "backend.txt", "before", "backend")]);
    let mut children = [f.request(), f.request()];
    children.sort_by(|a, b| a.model().cmp(b.model()));
    let [back_reply, front_reply] = children;
    let child_outcomes = front_reply.1["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["role"] == "tool")
        .map(|row| row["content"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        child_outcomes
            .iter()
            .filter(|output| output.contains("unknown tool"))
            .count(),
        3
    );
    assert!(child_outcomes.contains(&"patch must target an active assigned file"));
    assert!(
        front_reply
            .last()
            .contains("patch did not match exactly once")
    );
    assert_eq!(back_reply.last(), "patched assigned file");
    let row = json!({"path":"frontend.txt","applied_patches":1,"last_outcome":"conflict"});
    assert_eq!(f.get(&live, 'a').1["edits"], json!([row]));
    front_reply.send(
        400,
        json!({"error":{"message":"fixture refused the final reply"}}),
    );
    back_reply.answer();
    parent.calls(vec![
        call(
            "collect-front",
            "delegate_await",
            json!({"job_id":front_job}),
        ),
        call("collect-back", "delegate_await", json!({"job_id":back_job})),
        call(
            "collect-twice",
            "delegate_await",
            json!({"job_id":front_job}),
        ),
        call(
            "test",
            "host_exec",
            json!({"argv":["/bin/sh","integration.sh"]}),
        ),
    ]);
    let after = f.request();
    let results = after.1["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["role"] == "tool")
        .rev()
        .take(4)
        .map(|row| row["content"].as_str().unwrap())
        .collect::<Vec<_>>();
    let receipt: Value = serde_json::from_str(results[3]).unwrap();
    assert_eq!(receipt["edits"], json!([row]));
    assert_ne!(receipt["status"], "completed");
    assert_eq!(receipt["text"], "");
    assert_eq!(
        serde_json::from_str::<Value>(results[2]).unwrap()["edits"][0]["last_outcome"],
        "applied"
    );
    assert_eq!(
        serde_json::from_str::<Value>(results[1]).unwrap()["status"],
        "collected"
    );
    after.answer();
    let events = f.drain(&session, &run, 9);
    assert_eq!(events[8]["status"], "Succeeded", "{events:?}");
    assert_eq!(f.get(&live, 'a').1["edits"], receipt["edits"]);
    eprintln!(
        "scripted parallel workflow: {} ms",
        started.elapsed().as_millis()
    );
}

#[test]
fn writable_helper_cannot_launch_if_required_receipt_would_not_fit() {
    let f = Fixture::new(false, 185);
    let name = "a".repeat(100);
    std::fs::write(f.root.0.join(&name), "before").unwrap();
    let session = f.session(true, true, true);
    let run = f.submit(
        &session,
        json!({"input":"receipt budget","allow_helper_edits":true}),
    );
    f.request().calls(vec![start("bounded", "front", &[&name])]);
    let request = f.request();
    assert_eq!(request.model(), "parent");
    assert!(request.last().contains("output budget"));
    request.answer();
    f.drain(&session, &run, 1);
    assert_eq!(
        std::fs::read_to_string(f.root.0.join(name)).unwrap(),
        "before"
    );
}

#[test]
fn writable_helper_parent_stop_revokes_even_with_a_provider_still_running() {
    for cancel in [false, true] {
        let f = Fixture::new(false, 8192);
        let session = f.session(true, true, true);
        let run = f.submit(
            &session,
            json!({"input":"structured child","allow_helper_edits":true}),
        );
        f.request().calls(vec![start("editing", "front", &["a"])]);
        let first = f.request();
        let second = f.request();
        let (child, parent) = if first.model() == "front" {
            (first, second)
        } else {
            (second, first)
        };
        assert_eq!(child.model(), "front");
        let reply = parent.tool_output("start");
        let job = reply["job_id"].as_str().unwrap();
        let path = format!("/sessions/{session}/runs/{run}/helpers/{job}");
        assert_eq!(f.get(&path, 'a').1["status"], "running");

        // Leave the child's provider response deliberately pending while the
        // parent completes. A pending provider carries no in-flight write.
        if cancel {
            let (status, body) =
                f.post(&format!("/sessions/{session}/runs/{run}/cancel"), json!({}));
            assert_eq!(status, 200, "{body}");
            drop(parent);
        } else {
            parent.answer();
        }
        f.drain(&session, &run, 1);
        let (_, preview) = f.get(&path, 'a');
        assert_eq!(preview["status"], "cancelled");
        assert_eq!(preview["edits"][0]["last_outcome"], "not-run");

        // The parent is terminal and a different run can write the file
        // without having to wait for the old provider socket.
        let other = f.session(true, true, true);
        let next = f.submit(&other, json!({"input":"direct edit after parent stopped"}));
        f.request().calls(vec![patch(
            "parent-patch",
            "a",
            "real-bytes-123",
            "parent owns this now",
        )]);
        f.request().answer();
        assert_eq!(f.drain(&other, &next, 1)[0]["status"], "Succeeded");
        assert_eq!(
            std::fs::read_to_string(f.root.0.join("a")).unwrap(),
            "parent owns this now"
        );
        drop(child);
    }
}

#[test]
fn writable_helper_queued_grant_is_not_admitted_after_provider_is_disabled() {
    let f = Fixture::new(false, 8192);
    let session = f.session(true, true, true);
    let runs = format!("/sessions/{session}/runs");
    let run = f.submit(&session, json!({"input":"in progress"}));
    let first = f.request();
    assert_eq!(f.post(&runs, json!({"input":"next","delivery":"queue","submission_id":"queued","allow_helper_edits":true})).0, 202);
    assert_eq!(
        f.post("/config/providers", json!({"id":"mock","enabled":false}))
            .0,
        200
    );
    first.answer();
    f.drain(&session, &run, 0);
    let (status, _) = f.post(
        &format!("/sessions/{session}/inbox/queued/start"),
        json!({}),
    );
    assert_eq!(status, 409);
    let (_, inbox) = f.get(&format!("/sessions/{session}/inbox"), 'a');
    assert_eq!(inbox["items"][0]["allow_helper_edits"], true);
    assert!(f.upstream.try_recv().is_err());
}
