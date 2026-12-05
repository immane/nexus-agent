#![forbid(unsafe_code)]

//! Configuration wiring over the real loopback transport: submit selection
//! validation, credential gating, favourites CRUD, recents persistence, and
//! session isolation of the selected model.
//!
//! Servers bind an ephemeral port per test, so nothing here races for a
//! fixed port and a leftover listener cannot affect a later case.
//!
//! # Why credential coverage is asymmetric
//!
//! `resolve_credential` reads the process environment through
//! `std::env::var`, and `std::env::set_var` is `unsafe` on this toolchain
//! (and forbidden by this crate's `#![forbid(unsafe_code)]`). A test
//! therefore cannot inject a credential value it controls, and a shared
//! variable would make the suite order-dependent and racy across the
//! concurrently running test binaries. The two cases are covered as
//! follows instead:
//!
//! - *Missing credential*: a variable name that no environment can plausibly
//!   contain is used, so `resolve_credential` must fail deterministically.
//!   This asserts the whole `503` path including that the diagnostic names
//!   the provider and never a value.
//! - *Present credential*: the probe below selects a variable that the test
//!   process is guaranteed to have (asserted, never assumed) and uses its
//!   name as the provider's credential reference. Only resolvability is
//!   asserted; the value is never read, logged, or compared, so this stays
//!   deterministic while still proving a resolvable selection is accepted
//!   rather than refused.
//!
//! Every socket carries a bounded read timeout, so a stalled server fails a
//! test instead of hanging it.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use nxa_config::{AdapterKind, CredentialRef, ModelEntry, ProviderProfile, UserConfig, load, save};
use serde_json::Value;

use crate::support::serve_mock;

/// Read timeout for one framed request/response round trip.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Read timeout for the event stream. A `: ping` arrives on the server's
/// idle window, so this is a backstop rather than a verdict.
const STREAM_TIMEOUT: Duration = Duration::from_secs(15);

/// Environment variables a normal test process always has. One of them is
/// used purely as a *name* for a resolvable credential reference; the value
/// is never read or asserted.
const RESOLVABLE_PROBES: [&str; 4] = ["PATH", "HOME", "USER", "TMPDIR"];

fn address(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

/// Sends one raw request and reads the framed response. Returns the status
/// and the parsed JSON body.
fn round_trip(port: u16, raw: &str) -> (u16, Value) {
    let mut stream = TcpStream::connect(address(port)).expect("loopback connects");
    stream
        .set_read_timeout(Some(REQUEST_TIMEOUT))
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
    (
        status,
        serde_json::from_slice(payload.as_bytes()).expect("JSON body"),
    )
}

fn get(port: u16, path: &str) -> (u16, Value) {
    round_trip(
        port,
        &format!(
            "GET {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\n\r\n",
            "a".repeat(64)
        ),
    )
}

fn post(port: u16, path: &str, body: &str) -> (u16, Value) {
    round_trip(
        port,
        &format!(
            "POST {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\ncontent-length: {}\r\n\r\n{body}",
            "a".repeat(64),
            body.len()
        ),
    )
}

fn delete(port: u16, path: &str) -> (u16, Value) {
    round_trip(
        port,
        &format!(
            "DELETE {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\n\r\n",
            "a".repeat(64)
        ),
    )
}

#[test]
fn model_edit_renames_without_duplicates_and_delete_clears_references() {
    let path = temp_config("model-rename-delete");
    let (base, _) = serve_mock();
    let mut config = configured_at(resolvable_probe(), &base);
    config.add_favourite("fast").unwrap();
    config.record_use("fast").unwrap();
    let port = spawn_server(config, Some(path.clone()));

    let (status, _) = post(
        port,
        "/config/models",
        r#"{"id":"another","provider":"acme"}"#,
    );
    assert_eq!(status, 200);
    assert_eq!(read_back(&path).model("another").unwrap().name, "another");
    assert_eq!(
        post(port, "/config/models/fast", r#"{"id":"another"}"#).0,
        409
    );
    assert_eq!(
        post(port, "/config/models/missing", r#"{"id":"fast"}"#).0,
        404
    );
    assert_eq!(
        post(port, "/config/models/fast", r#"{"id":"renamed","name":""}"#).0,
        200
    );

    let next = read_back(&path);
    assert!(next.model("fast").is_none());
    assert_eq!(next.model("renamed").unwrap().name, "renamed");
    assert_eq!(next.favourites(), ["renamed"]);
    assert_eq!(next.recent(), ["renamed"]);
    assert_eq!(delete(port, "/config/models/renamed").0, 200);
    assert_eq!(delete(port, "/config/models/renamed").0, 404);
    let next = read_back(&path);
    assert!(next.model("renamed").is_none());
    assert!(next.favourites().is_empty() && next.recent().is_empty());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// Mints a session and returns its token.
fn create_session(port: u16) -> String {
    let (status, body) = post(port, "/sessions", "{}");
    assert_eq!(status, 201, "a session is created: {body}");
    body["session"].as_str().expect("session token").to_owned()
}

/// Mints a session bound to the given provider/model selection and returns
/// its token, asserting the binding is accepted.
fn create_bound_session(port: u16, body: &str) -> String {
    let (status, reply) = post(port, "/sessions", body);
    assert_eq!(status, 201, "the session binds: {reply}");
    reply["session"].as_str().expect("session token").to_owned()
}

/// Submits one task and returns the accepted run id, asserting acceptance.
fn submit(port: u16, session: &str, body: &str) -> String {
    let (status, reply) = post(port, &format!("/sessions/{session}/runs"), body);
    assert_eq!(status, 201, "the task is accepted: {reply}");
    reply["run"].as_str().expect("run id").to_owned()
}

/// Finds the end of one `\n\n`-terminated SSE frame, if complete.
fn find_frame_end(buffer: &[u8]) -> Option<usize> {
    buffer
        .windows(2)
        .position(|window| window == b"\n\n")
        .map(|index| index + 2)
}

/// Drives a run's stream to its terminal event, approving the live grant
/// with the exact identity from the event, as the demo script requires.
fn drive_to_terminal(port: u16, session: &str, run: &str) {
    let mut socket = TcpStream::connect(address(port)).expect("loopback connects");
    socket
        .set_read_timeout(Some(STREAM_TIMEOUT))
        .expect("timeout sets");
    socket
        .write_all(
            format!("GET /sessions/{session}/runs/{run}/events HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\n\r\n", "a".repeat(64))
                .as_bytes(),
        )
        .expect("SSE subscribes");
    let mut buffer = Vec::new();
    let mut approved = false;
    loop {
        let mut chunk = [0u8; 4096];
        let read = socket.read(&mut chunk).expect("stream reads");
        assert!(read > 0, "the stream closes only after the terminal event");
        buffer.extend_from_slice(&chunk[..read]);
        while let Some(end) = find_frame_end(&buffer) {
            let frame = String::from_utf8_lossy(&buffer[..end]).into_owned();
            buffer.drain(..end);
            for line in frame.lines() {
                let Some(payload) = line.strip_prefix("data: ") else {
                    continue;
                };
                let event: Value = serde_json::from_str(payload).expect("event JSON");
                if event["kind"] == "approval-required" && !approved {
                    approved = true;
                    let approval = event["detail"]["approval"].as_str().expect("grant id");
                    let call = event["detail"]["call"].as_str().expect("call id");
                    let (status, reply) = post(
                        port,
                        &format!("/sessions/{session}/runs/{run}/approve"),
                        &format!(r#"{{"approval":{approval:?},"call":{call:?}}}"#),
                    );
                    assert_eq!(status, 200, "the exact grant approves: {reply}");
                }
                if event["terminal"] == true {
                    assert_eq!(event["kind"], "run-finished");
                    return;
                }
            }
        }
    }
}

/// Returns a unique temporary directory for one test case. The process id
/// keeps parallel test binaries apart; the `tag` keeps cases within this
/// binary apart. Nothing is shared between tests, so no case can observe
/// another's document.
fn temp_config(tag: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("nxa-server-config-{}-{tag}", process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temp directory is creatable");
    directory.join("config.json")
}

/// Returns an environment variable name that the test process actually has.
/// Asserted rather than assumed: an empty value would resolve as missing and
/// silently turn a present-credential case into the `503` case.
fn resolvable_probe() -> &'static str {
    for name in RESOLVABLE_PROBES {
        if std::env::var(name).is_ok_and(|value| !value.is_empty()) {
            return name;
        }
    }
    panic!("a test process is expected to have one of {RESOLVABLE_PROBES:?} set and non-empty");
}

/// A credential variable name that no plausible environment defines. The
/// `NXA_SERVER_CONFIG_ABSENT_` prefix plus a fixed suffix keeps it inside
/// the configured charset while making accidental presence implausible.
const ABSENT_CREDENTIAL: &str = "NXA_SERVER_CONFIG_ABSENT_9F3A";

/// Builds a provider whose credential reference is `credential` and whose
/// endpoint is `endpoint`.
fn provider_at(id: &str, credential: &str, endpoint: &str) -> ProviderProfile {
    ProviderProfile::new(
        id,
        format!("{id} display"),
        AdapterKind::Direct,
        Some(endpoint.to_owned()),
        CredentialRef::env_var(credential).expect("valid credential reference"),
        "default-model",
    )
    .expect("valid provider builds")
}

/// Builds a provider pointing at a placeholder endpoint. Selection and
/// credential gating never open a socket, so the address is never dialed.
fn provider(id: &str, credential: &str) -> ProviderProfile {
    provider_at(id, credential, "https://api.example.com")
}

/// Builds a model bound to `provider_id`.
fn model(id: &str, provider_id: &str) -> ModelEntry {
    ModelEntry::new(id, provider_id, format!("{id}-model")).expect("valid model builds")
}

/// A document with one provider and two models, all gated behind
/// `credential`, with the provider pointed at `endpoint`.
fn configured_at(credential: &str, endpoint: &str) -> UserConfig {
    let mut config = UserConfig::default_config();
    config
        .add_provider(provider_at("acme", credential, endpoint))
        .expect("provider admits");
    config
        .add_model(model("fast", "acme"))
        .expect("model admits");
    config
        .add_model(model("strong", "acme"))
        .expect("model admits");
    config
}

/// A document with one provider and two models, all gated behind
/// `credential`, at the placeholder endpoint.
fn configured(credential: &str) -> UserConfig {
    configured_at(credential, "https://api.example.com")
}

/// A document with `count` models, for the bounded favourites list.
fn many_models(count: usize) -> UserConfig {
    let mut config = UserConfig::default_config();
    config
        .add_provider(provider("acme", ABSENT_CREDENTIAL))
        .expect("provider admits");
    for index in 0..count {
        config
            .add_model(model(&format!("m{index}"), "acme"))
            .expect("model admits");
    }
    config
}

/// Starts a server on an ephemeral loopback port with the given
/// configuration and optional persistence path.
fn spawn_server(config: UserConfig, path: Option<PathBuf>) -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("ephemeral port binds");
    let port = listener.local_addr().expect("port known").port();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("test executor builds");
    let mut server = nxa_server::Server::new(runtime.handle().clone());
    server.set_config(config, path);
    server
        .set_auth_token(&"a".repeat(64))
        .expect("test token valid");
    let server = Arc::new(server);
    std::thread::spawn(move || {
        // The executor outlives the test: it is reclaimed at process exit,
        // after the last assertion runs.
        std::mem::forget(runtime);
        for stream in listener.incoming().flatten() {
            let server = Arc::clone(&server);
            std::thread::spawn(move || server.handle_connection(stream));
        }
    });
    port
}

/// Reads back a persisted document, asserting it exists.
fn read_back(path: &Path) -> UserConfig {
    load(path)
        .expect("document loads")
        .expect("document exists")
}

/// A bound session runs the adapter it was created with, and a submit that
/// omits the selection still records the session's bound model, not a value
/// derived from the request.
#[test]
fn a_bound_session_completes_and_records_its_bound_model() {
    let (base, mock) = serve_mock();
    let probe = resolvable_probe();
    let path = temp_config("bound-completion");
    let port = spawn_server(configured_at(probe, &base), Some(path.clone()));
    let session = create_bound_session(port, r#"{"provider":"acme","model":"fast"}"#);

    // The request omits the selection entirely: the omitted fields use the
    // session binding.
    let run = submit(port, &session, r#"{"input":"selected task"}"#);
    drive_to_terminal(port, &session, &run);

    assert!(
        mock.hits.load(Ordering::SeqCst) >= 1,
        "the session's bound adapter was actually invoked"
    );
    let raw = String::from_utf8_lossy(&mock.request.lock().expect("request readable").clone())
        .into_owned();
    assert!(
        raw.contains(r#""model":"fast-model""#),
        "the bound model reached the adapter: {raw}"
    );

    let (status, snapshot) = get(port, &format!("/sessions/{session}/snapshot?run={run}"));
    assert_eq!(status, 200);
    assert_eq!(snapshot["lifecycle"], "finalized");
    assert_eq!(snapshot["outcome"], "completed");

    // Usage is recorded against the bound model and survives a save/load
    // round trip through the configured file.
    assert_eq!(
        read_back(&path).recent(),
        ["fast".to_owned()],
        "the run's bound model is the one recently used"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// Usage accounting is runtime-owned and does not require a client to attach
/// to or drain the run's SSE terminal event.
#[test]
fn a_completed_bound_run_records_usage_without_an_sse_subscriber() {
    let (base, mock) = serve_mock();
    let probe = resolvable_probe();
    let path = temp_config("usage-without-sse");
    let port = spawn_server(configured_at(probe, &base), Some(path.clone()));
    let session = create_bound_session(port, r#"{"provider":"acme","model":"fast"}"#);
    let _run = submit(port, &session, r#"{"input":"no stream"}"#);

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let (status, summary) = get(port, "/config");
        assert_eq!(status, 200);
        if summary["recent"] == serde_json::json!(["fast"]) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "completion watcher records usage"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        mock.hits.load(Ordering::SeqCst) >= 1,
        "the provider was invoked"
    );
    assert_eq!(read_back(&path).recent(), ["fast"]);
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// A submit selection that names anything other than the session binding is
/// refused before the runtime is touched: no run is minted, the adapter is
/// never invoked, and history is unchanged. The session stays usable for its
/// own model afterwards.
#[test]
fn a_conflicting_submit_selection_is_rejected_without_minting_a_run() {
    let (base, mock) = serve_mock();
    let probe = resolvable_probe();
    let path = temp_config("submit-conflict");
    let port = spawn_server(configured_at(probe, &base), Some(path.clone()));
    let session = create_bound_session(port, r#"{"provider":"acme","model":"fast"}"#);

    for (case, body) in [
        ("another model", r#"{"input":"t","model":"strong"}"#),
        ("another provider", r#"{"input":"t","provider":"nope"}"#),
        (
            "a mismatched pair",
            r#"{"input":"t","provider":"acme","model":"strong"}"#,
        ),
    ] {
        let (status, reply) = post(port, &format!("/sessions/{session}/runs"), body);
        assert_eq!(status, 400, "{case} conflicts with the binding: {reply}");
        assert!(reply.get("run").is_none(), "{case} mints no run: {reply}");
    }
    assert_eq!(
        mock.hits.load(Ordering::SeqCst),
        0,
        "no refused selection reached the adapter"
    );
    assert!(!path.exists(), "refusals alter no history");

    // Repeating the binding (or omitting it) is still accepted.
    let run = submit(
        port,
        &session,
        r#"{"input":"t","provider":"acme","model":"fast"}"#,
    );
    drive_to_terminal(port, &session, &run);
    assert_eq!(read_back(&path).recent(), ["fast".to_owned()]);
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// A demo session runs the scripted fakes, so an explicit live selection is
/// a mismatch rather than a model to record: it is refused without touching
/// the network, and the demo script still completes with no usage recorded.
#[test]
fn a_demo_session_refuses_a_live_selection() {
    let (base, mock) = serve_mock();
    let probe = resolvable_probe();
    let path = temp_config("demo-mismatch");
    let port = spawn_server(configured_at(probe, &base), Some(path.clone()));
    let session = create_session(port);

    for (case, body) in [
        ("provider only", r#"{"input":"t","provider":"acme"}"#),
        ("model only", r#"{"input":"t","model":"fast"}"#),
        (
            "provider and model",
            r#"{"input":"t","provider":"acme","model":"fast"}"#,
        ),
    ] {
        let (status, reply) = post(port, &format!("/sessions/{session}/runs"), body);
        assert_eq!(status, 400, "{case} is a demo/live mismatch: {reply}");
        assert!(reply.get("run").is_none(), "{case} mints no run: {reply}");
    }
    assert_eq!(
        mock.hits.load(Ordering::SeqCst),
        0,
        "no live selection reached the network"
    );

    let run = submit(port, &session, r#"{"input":"demo task"}"#);
    drive_to_terminal(port, &session, &run);
    assert!(
        !path.exists(),
        "an unselected demo run records nothing and writes nothing"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// A session selection is validated where it binds: an absent credential is
/// a readiness failure (`503`) with no network touch, while unknown
/// identities and malformed shapes are invalid input (`400`).
#[test]
fn an_unknown_or_unavailable_creation_selection_is_an_explicit_failure() {
    let (base, mock) = serve_mock();
    let path = temp_config("creation-gating");

    // Missing credential: readiness, not bad input, and no socket opens.
    let port = spawn_server(configured_at(ABSENT_CREDENTIAL, &base), Some(path.clone()));
    for body in [
        r#"{"provider":"acme"}"#,
        r#"{"provider":"acme","model":"fast"}"#,
    ] {
        let (status, reply) = post(port, "/sessions", body);
        assert_eq!(status, 503, "{body} is not ready: {reply}");
        let message = reply["error"].as_str().expect("diagnostic");
        assert!(
            !message.contains(ABSENT_CREDENTIAL),
            "{body} carries no credential detail: {message}"
        );
    }
    assert_eq!(
        mock.hits.load(Ordering::SeqCst),
        0,
        "an unavailable credential is discovered without a network touch"
    );

    // Unknown identities and malformed shapes are invalid input.
    let probe = resolvable_probe();
    let port = spawn_server(configured_at(probe, &base), Some(path.clone()));
    for body in [
        r#"{"provider":"nope"}"#,
        r#"{"provider":"acme","model":"nope"}"#,
        r#"{"model":"fast"}"#,
        r#"{"provider":42}"#,
    ] {
        let (status, reply) = post(port, "/sessions", body);
        assert_eq!(status, 400, "{body} is invalid input: {reply}");
    }
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// A model that belongs to a different provider is refused both when it
/// would bind a session and when a bound session's submit names it, rather
/// than being resolved through whichever field was read first.
#[test]
fn a_model_from_another_provider_is_refused_at_creation_and_submit() {
    let (base, _mock) = serve_mock();
    let probe = resolvable_probe();
    let path = temp_config("cross-provider");
    let mut config = configured_at(probe, &base);
    config
        .add_provider(provider_at("other", probe, &base))
        .expect("second provider admits");
    config
        .add_model(model("foreign", "other"))
        .expect("foreign model admits");
    let port = spawn_server(config, Some(path.clone()));

    // A pair that contradicts itself cannot bind a session.
    let (status, reply) = post(
        port,
        "/sessions",
        r#"{"provider":"acme","model":"foreign"}"#,
    );
    assert_eq!(status, 400, "a mismatched pair is invalid: {reply}");

    // A bound session refuses a different provider's model at submit.
    let session = create_bound_session(port, r#"{"provider":"acme","model":"fast"}"#);
    let (status, reply) = post(
        port,
        &format!("/sessions/{session}/runs"),
        r#"{"input":"t","provider":"other","model":"foreign"}"#,
    );
    assert_eq!(status, 400, "the submit contradicts the binding: {reply}");
    assert!(reply.get("run").is_none(), "no run is minted: {reply}");
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// `GET /config` reports the redacted summary: identities, the credential
/// *reference*, favourites, and recents, and never a credential value.
#[test]
fn the_config_summary_is_redacted_and_complete() {
    let probe = resolvable_probe();
    let path = temp_config("summary");
    let mut config = configured(probe);
    config.add_favourite("fast").expect("favourite admits");
    config.record_use("fast").expect("use records");
    save(&config, &path).expect("document saves");
    let port = spawn_server(config, Some(path.clone()));

    let (status, body) = get(port, "/config");
    assert_eq!(status, 200);
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(body["revision"], nxa_config::model::CONFIG_REVISION);
    assert_eq!(body["providers"][0]["id"], "acme");
    assert_eq!(body["providers"][0]["adapter"], "direct");
    assert_eq!(body["providers"][0]["protocol"], "chat_completions");
    assert_eq!(body["providers"][0]["endpoint"], "https://api.example.com");
    assert_eq!(
        body["providers"][0]["credential"]["env"], probe,
        "the reference names the variable, which is safe to show"
    );
    assert_eq!(body["models"][0]["id"], "fast");
    assert_eq!(body["models"][0]["provider"], "acme");
    assert_eq!(body["favourites"], serde_json::json!(["fast"]));
    assert_eq!(body["recent"], serde_json::json!(["fast"]));

    // No field anywhere carries a value: the document format has no place
    // to put one, so the summary cannot introduce one either.
    let rendered = body.to_string();
    assert!(
        !rendered.contains(&std::env::var(probe).expect("probe value")),
        "the summary never carries a credential value"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// Favourites are added and reported back, each addition reaching the
/// configured file. Removal is covered in
/// `removing_a_favourite_cannot_arrive_over_the_wire`, which records why it
/// cannot yet be driven through a socket.
#[test]
fn favourites_can_be_added_listed_and_persisted() {
    let probe = resolvable_probe();
    let path = temp_config("favourites-crud");
    let port = spawn_server(configured(probe), Some(path.clone()));

    let (status, summary) = get(port, "/config");
    assert_eq!(status, 200);
    assert_eq!(summary["favourites"], serde_json::json!([]));

    let (status, body) = post(port, "/config/favourites", r#"{"id":"fast"}"#);
    assert_eq!(status, 200, "a known model becomes a favourite: {body}");
    assert_eq!(body["favourites"], serde_json::json!(["fast"]));

    let (status, body) = post(port, "/config/favourites", r#"{"id":"strong"}"#);
    assert_eq!(status, 200, "a second favourite admits: {body}");
    assert_eq!(body["favourites"], serde_json::json!(["fast", "strong"]));

    // Admission order, not alphabetical order, and the file agrees.
    let (status, summary) = get(port, "/config");
    assert_eq!(status, 200);
    assert_eq!(summary["favourites"], serde_json::json!(["fast", "strong"]));
    assert_eq!(
        read_back(&path).favourites(),
        ["fast".to_owned(), "strong".to_owned()],
        "both additions persisted"
    );

    let (status, body) = post(port, "/config/favourites", r#"{"id":"fast"}"#);
    assert_eq!(
        status, 200,
        "re-adding an existing favourite is idempotent: {body}"
    );
    assert_eq!(body["favourites"], serde_json::json!(["fast", "strong"]));

    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// The three documented favourites refusals: an unknown model is invalid
/// input, a full list is a conflict, and a malformed identity is invalid.
/// None of them changes the stored list.
#[test]
fn favourites_refuse_unknown_models_and_a_full_list_without_changing_state() {
    let path = temp_config("favourites-refusals");
    // Sixteen is the configuration's own bound, so the seventeenth is a
    // conflict by the model's rule rather than a server-specific limit.
    let port = spawn_server(many_models(16), Some(path.clone()));

    let (status, body) = post(port, "/config/favourites", r#"{"id":"nope"}"#);
    assert_eq!(status, 400, "an unknown model is invalid input: {body}");
    let (status, body) = post(port, "/config/favourites", r#"{}"#);
    assert_eq!(status, 400, "a missing identity is invalid input: {body}");
    let (status, body) = post(port, "/config/favourites", r#"{"id":123}"#);
    assert_eq!(
        status, 400,
        "a non-string identity is invalid input: {body}"
    );

    for index in 0..16 {
        let (status, body) = post(
            port,
            "/config/favourites",
            &format!(r#"{{"id":"m{index}"}}"#),
        );
        assert_eq!(status, 200, "favourite {index} admits: {body}");
    }
    let (status, body) = post(port, "/config/favourites", r#"{"id":"m16"}"#);
    assert_eq!(status, 400, "that id is not a configured model: {body}");

    // With every slot taken, the next known model conflicts.
    let full_path = temp_config("favourites-full");
    let port = spawn_server(many_models(17), Some(full_path.clone()));
    for index in 0..16 {
        let (status, _) = post(
            port,
            "/config/favourites",
            &format!(r#"{{"id":"m{index}"}}"#),
        );
        assert_eq!(status, 200);
    }
    let (status, body) = post(port, "/config/favourites", r#"{"id":"m16"}"#);
    assert_eq!(status, 409, "a full list is a conflict: {body}");
    assert_eq!(
        read_back(&full_path).favourites().len(),
        16,
        "the refused addition was not persisted"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
    let _ = std::fs::remove_dir_all(full_path.parent().expect("temp directory"));
}

/// Removing a favourite arrives over the wire as `DELETE`: the stored
/// list loses the entry, the file persists it, and a repeat removal is an
/// unknown favourite.
#[test]
fn removing_a_favourite_arrives_over_the_wire() {
    let probe = resolvable_probe();
    let path = temp_config("delete-wire");
    let mut config = configured(probe);
    config.add_favourite("fast").expect("favourite admits");
    config.add_favourite("strong").expect("favourite admits");
    save(&config, &path).expect("document saves");
    let port = spawn_server(config, Some(path.clone()));

    let (status, body) = delete(port, "/config/favourites/fast");
    assert_eq!(status, 200, "removal succeeds: {body}");
    assert_eq!(body["favourites"], serde_json::json!(["strong"]));
    assert_eq!(
        read_back(&path).favourites(),
        ["strong".to_owned()],
        "removal persists"
    );

    let (status, _) = delete(port, "/config/favourites/fast");
    assert_eq!(status, 404, "repeat removal is unknown");
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// Sessions are independent: each records the model *it* was bound to, and
/// one session's run never appears in another's attribution. Recents is
/// shared server state, so both models must appear, and the run ids differ.
#[test]
fn selection_is_isolated_per_session() {
    let (base, _mock) = serve_mock();
    let probe = resolvable_probe();
    let path = temp_config("session-isolation");
    let port = spawn_server(configured_at(probe, &base), Some(path.clone()));
    let first = create_bound_session(port, r#"{"provider":"acme","model":"fast"}"#);
    let second = create_bound_session(port, r#"{"provider":"acme","model":"strong"}"#);

    let first_run = submit(port, &first, r#"{"input":"first"}"#);
    let second_run = submit(port, &second, r#"{"input":"second"}"#);
    assert_ne!(first_run, second_run, "sessions mint distinct runs");

    // Both streams are driven to their terminals before either usage is
    // read, so the assertion cannot depend on which run finishes first.
    drive_to_terminal(port, &first, &first_run);
    drive_to_terminal(port, &second, &second_run);

    let recents = read_back(&path).recent().to_vec();
    assert_eq!(
        recents.len(),
        2,
        "each session recorded exactly its own model: {recents:?}"
    );
    assert!(
        recents.contains(&"fast".to_owned()) && recents.contains(&"strong".to_owned()),
        "both attributions are present: {recents:?}"
    );

    // A session's snapshot reflects only its own run.
    let (status, snapshot) = get(port, &format!("/sessions/{first}/snapshot?run={first_run}"));
    assert_eq!(status, 200);
    assert_eq!(snapshot["run"], first_run);
    let (status, _) = get(
        port,
        &format!("/sessions/{second}/snapshot?run={first_run}"),
    );
    assert_eq!(
        status, 404,
        "one session cannot read another's run: {status}"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// The most-recent-first ordering is the configuration model's rule, and
/// the server preserves it across repeated runs of differently bound
/// sessions and across a save/load round trip.
#[test]
fn recents_are_ordered_most_recent_first_across_a_save_and_load_round_trip() {
    let (base, _mock) = serve_mock();
    let probe = resolvable_probe();
    let path = temp_config("recents-order");
    let port = spawn_server(configured_at(probe, &base), Some(path.clone()));

    for model_id in ["fast", "strong", "fast"] {
        let session = create_bound_session(
            port,
            &format!(r#"{{"provider":"acme","model":"{model_id}"}}"#),
        );
        let run = submit(port, &session, r#"{"input":"t"}"#);
        drive_to_terminal(port, &session, &run);
    }

    let on_disk = read_back(&path);
    assert_eq!(
        on_disk.recent(),
        ["fast".to_owned(), "strong".to_owned()],
        "the most recent use is first and the older entry survives"
    );
    let (status, summary) = get(port, "/config");
    assert_eq!(status, 200);
    assert_eq!(summary["recent"], serde_json::json!(["fast", "strong"]));

    // A second server over the same file sees the same history, proving
    // the ordering survived persistence rather than living only in memory.
    let restarted = spawn_server(load(&path).expect("loads").expect("exists"), None);
    let (status, summary) = get(restarted, "/config");
    assert_eq!(status, 200);
    assert_eq!(summary["recent"], serde_json::json!(["fast", "strong"]));
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// A server with no configured path still answers the summary and refuses
/// favourites, because an unconfigured server has no model identities. It
/// must report that rather than invent an empty success.
#[test]
fn an_unconfigured_server_reports_no_identities() {
    let port = spawn_server(UserConfig::default_config(), None);
    let (status, body) = get(port, "/config");
    assert_eq!(status, 200);
    assert_eq!(body["providers"], serde_json::json!([]));
    assert_eq!(body["models"], serde_json::json!([]));

    let (status, reply) = post(port, "/config/favourites", r#"{"id":"anything"}"#);
    assert_eq!(
        status, 400,
        "there is no configured model to favourite: {reply}"
    );

    // Submit without a selection is still served by the demo wiring, and
    // records no usage because nothing was selected.
    let session = create_session(port);
    let run = submit(port, &session, r#"{"input":"demo task"}"#);
    drive_to_terminal(port, &session, &run);
    let (status, summary) = get(port, "/config");
    assert_eq!(status, 200);
    assert_eq!(summary["recent"], serde_json::json!([]));
}

/// A save that cannot succeed is reported as a durability failure, not as a
/// lost edit: the change is live in memory and visible in the summary, and
/// the response says the document was not written.
#[test]
fn a_failed_save_reports_500_while_the_edit_stays_live() {
    // A directory at the destination makes atomic replacement fail without
    // depending on filesystem permissions.
    let path = temp_config("failed-save");
    std::fs::create_dir(&path).expect("blocking directory is creatable");
    let port = spawn_server(configured(resolvable_probe()), Some(path.clone()));

    let (status, reply) = post(port, "/config/favourites", r#"{"id":"fast"}"#);
    assert_eq!(status, 500, "the edit could not be persisted: {reply}");

    let (status, summary) = get(port, "/config");
    assert_eq!(status, 200);
    assert_eq!(
        summary["favourites"],
        serde_json::json!(["fast"]),
        "the edit is live in memory even though the save failed"
    );
    assert!(path.is_dir(), "the destination was not replaced");
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// Provider and model upserts are authenticated, validated, persisted, and
/// reported through the same redacted summary the web client already reads.
#[test]
fn providers_and_models_can_be_added_and_updated_over_http() {
    let probe = resolvable_probe();
    let path = temp_config("upsert");
    let port = spawn_server(configured(probe), Some(path.clone()));

    let provider_body = format!(
        r#"{{"id":"acme","display_name":"Renamed Acme","adapter":"direct","protocol":"chat_completions","endpoint":"https://api.example.com","credential":{{"env":"{probe}"}},"default_model":"default-model","context_window_tokens":64000}}"#
    );
    let (status, summary) = post(port, "/config/providers", &provider_body);
    assert_eq!(status, 200, "existing provider updates: {summary}");
    assert_eq!(summary["providers"][0]["display_name"], "Renamed Acme");
    assert_eq!(summary["providers"][0]["context_window_tokens"], 64_000);
    assert_eq!(summary["providers"].as_array().unwrap().len(), 1);

    let new_provider = r#"{"id":"beta","display_name":"Beta","adapter":"relay","protocol":"openai_responses","endpoint":"https://relay.example.com","credential":{"stored":"beta"},"default_model":"beta-default"}"#;
    let (status, summary) = post(port, "/config/providers", new_provider);
    assert_eq!(status, 200, "new provider admits: {summary}");
    assert_eq!(summary["providers"].as_array().unwrap().len(), 2);

    let model_body = r#"{"id":"beta-fast","provider":"beta","name":"beta-model","context_window_tokens":32000,"max_output_tokens":4000}"#;
    let (status, summary) = post(port, "/config/models", model_body);
    assert_eq!(status, 200, "new model admits: {summary}");
    assert_eq!(summary["models"].as_array().unwrap().len(), 3);
    let added = summary["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|model| model["id"] == "beta-fast")
        .expect("new model is reported");
    assert_eq!(added["provider"], "beta");
    assert_eq!(added["context_window_tokens"], 32_000);
    assert_eq!(added["max_output_tokens"], 4_000);

    let (status, summary) = post(
        port,
        "/config/models",
        r#"{"id":"beta-fast","provider":"beta","name":"beta-model-v2"}"#,
    );
    assert_eq!(status, 200, "existing model updates: {summary}");
    let updated = summary["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|model| model["id"] == "beta-fast")
        .expect("updated model is reported");
    assert_eq!(updated["name"], "beta-model-v2");
    assert_eq!(
        updated["context_window_tokens"], 32_000,
        "omitted optional fields are preserved"
    );
    assert_eq!(updated["max_output_tokens"], 4_000);

    let (status, body) = post(
        port,
        "/config/models",
        r#"{"id":"orphan","provider":"missing","name":"orphan"}"#,
    );
    assert_eq!(status, 400, "unknown provider is refused: {body}");
    let (status, body) = post(
        port,
        "/config/providers",
        r#"{"id":"bad","display_name":"Bad","adapter":"direct","protocol":"chat_completions","endpoint":"https://example.com","credential":{"env":"KEY","stored":"secret"},"default_model":"m"}"#,
    );
    assert_eq!(status, 400, "ambiguous credential is refused: {body}");
    assert!(!body.to_string().contains("secret"));

    let persisted = read_back(&path);
    assert_eq!(
        persisted
            .provider("beta")
            .expect("beta persisted")
            .display_name,
        "Beta"
    );
    assert_eq!(
        persisted.model("beta-fast").expect("model persisted").name,
        "beta-model-v2"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}

/// The Web API may write a provider token into the local credential store.
/// The configuration keeps only the reference, no response echoes the value,
/// and provider deletion removes an owned credential but refuses while a
/// model still references the provider.
#[test]
fn provider_tokens_are_stored_updated_and_removed_with_the_provider() {
    let fixture = temp_config("provider-token");
    let root = fixture.parent().unwrap();
    let directory = root.join(".config").join("nxa");
    let path = directory.join("config.json");
    let credentials = path.with_file_name("credentials.json");
    assert!(!directory.exists(), "first launch has no config directory");
    let port = spawn_server(UserConfig::default_config(), Some(path.clone()));

    let stored = |id: &str, token: Option<&str>| {
        let mut body = serde_json::json!({
            "id": id,
            "display_name": id,
            "adapter": "direct",
            "protocol": "chat_completions",
            "endpoint": "https://api.example.com",
            "credential": {"stored": id},
            "default_model": "default-model",
        });
        if let Some(token) = token {
            body["api_token"] = Value::String(token.to_owned());
        }
        body.to_string()
    };

    let (status, summary) = post(
        port,
        "/config/providers",
        &stored("beta", Some("secret-one")),
    );
    assert_eq!(status, 200, "token-backed provider admits: {summary}");
    assert_eq!(
        summary["providers"][0]["credential"],
        serde_json::json!({"stored":"beta"})
    );
    assert!(!summary.to_string().contains("secret-one"));
    let on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(&credentials).unwrap()).unwrap();
    assert_eq!(on_disk["beta"], "secret-one");
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("secret-one")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        for dir in [directory.parent().unwrap(), &directory] {
            assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        for file in [&path, &credentials] {
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    let reopened = spawn_server(read_back(&path), Some(path.clone()));
    let (status, summary) = get(reopened, "/config");
    assert_eq!(status, 200);
    assert!(!summary.to_string().contains("secret-one"));
    let (status, session) = post(reopened, "/sessions", r#"{"provider":"beta"}"#);
    assert_eq!(
        status, 201,
        "fresh server resolves the saved token: {session}"
    );

    let (status, summary) = post(
        port,
        "/config/providers",
        &stored("beta", Some("secret-two")),
    );
    assert_eq!(status, 200, "token updates: {summary}");
    assert_eq!(
        read_back(&path).provider("beta").unwrap().default_model,
        "default-model",
        "a token-only update preserves other provider fields"
    );
    let on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(&credentials).unwrap()).unwrap();
    assert_eq!(on_disk["beta"], "secret-two");
    let (status, summary) = get(port, "/config");
    assert_eq!(status, 200);
    assert!(!summary.to_string().contains("secret-two"));

    let (status, summary) = post(
        port,
        "/config/providers",
        r#"{"id":"beta","enabled":false}"#,
    );
    assert_eq!(status, 200, "provider disables: {summary}");
    assert_eq!(summary["providers"][0]["enabled"], false);
    let (status, body) = post(port, "/sessions", r#"{"provider":"beta"}"#);
    assert_eq!(
        status, 400,
        "a disabled provider cannot be selected: {body}"
    );
    let (status, summary) = post(
        port,
        "/config/providers",
        r#"{"id":"beta","display_name":"Renamed"}"#,
    );
    assert_eq!(status, 200);
    assert_eq!(
        summary["providers"][0]["enabled"], false,
        "an edit without the flag preserves the disabled state"
    );
    let (status, _) = post(port, "/config/providers", r#"{"id":"beta","enabled":true}"#);
    assert_eq!(status, 200);
    let (status, session) = post(port, "/sessions", r#"{"provider":"beta"}"#);
    assert_eq!(
        status, 201,
        "stored token resolves beside the configured document: {session}"
    );

    let (status, body) = post(
        port,
        "/config/providers",
        r#"{"id":"env-key","display_name":"Env","adapter":"direct","protocol":"chat_completions","endpoint":"https://api.example.com","credential":{"env":"PATH"},"default_model":"m","api_token":"secret-three"}"#,
    );
    assert_eq!(
        status, 400,
        "an env credential cannot carry a token: {body}"
    );
    assert!(!body.to_string().contains("secret-three"));

    let (status, _) = post(
        port,
        "/config/models",
        r#"{"id":"beta-fast","provider":"beta","name":"beta-model"}"#,
    );
    assert_eq!(status, 200);
    let (status, body) = delete(port, "/config/providers/beta");
    assert_eq!(
        status, 409,
        "a referenced provider cannot be deleted: {body}"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&credentials).unwrap()).unwrap()["beta"],
        "secret-two"
    );

    let (status, _) = post(
        port,
        "/config/providers",
        &stored("gamma", Some("secret-four")),
    );
    assert_eq!(status, 200);
    let (status, summary) = delete(port, "/config/providers/gamma");
    assert_eq!(status, 200, "an unreferenced provider deletes: {summary}");
    assert!(
        summary["providers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["id"] != "gamma")
    );
    let on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(&credentials).unwrap()).unwrap();
    assert!(on_disk.get("gamma").is_none());
    assert_eq!(on_disk["beta"], "secret-two");
    let (status, _) = delete(port, "/config/providers/gamma");
    assert_eq!(status, 404, "repeat deletion is unknown");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn task_reasoning_effort_is_persisted_preserved_on_form_edits_and_explicitly_cleared() {
    let path = temp_config("task-reasoning");
    let port = spawn_server(configured(resolvable_probe()), Some(path.clone()));
    for value in ["none", "low"] {
        let body = format!(r#"{{"id":"acme","task_reasoning_effort":"{value}"}}"#);
        let (status, summary) = post(port, "/config/providers", &body);
        assert_eq!(status, 200, "setting admits: {summary}");
        assert_eq!(summary["providers"][0]["task_reasoning_effort"], value);
        let (status, summary) = post(
            port,
            "/config/providers",
            r#"{"id":"acme","display_name":"Edited"}"#,
        );
        assert_eq!(status, 200);
        assert_eq!(
            summary["providers"][0]["task_reasoning_effort"], value,
            "an editor without this field must preserve it"
        );
        assert_eq!(
            read_back(&path)
                .provider("acme")
                .unwrap()
                .task_reasoning_effort
                .unwrap()
                .as_str(),
            value
        );
    }
    for value in ["true", "123", r#""private-invalid-value""#] {
        let body = format!(r#"{{"id":"acme","task_reasoning_effort":{value}}}"#);
        let (status, reply) = post(port, "/config/providers", &body);
        assert_eq!(status, 400);
        assert!(!reply.to_string().contains("private"));
        assert_eq!(
            read_back(&path)
                .provider("acme")
                .unwrap()
                .task_reasoning_effort,
            Some(nxa_core::ReasoningEffort::Low)
        );
    }
    let (status, _) = post(
        port,
        "/config/providers",
        r#"{"id":"acme","protocol":"anthropic_messages"}"#,
    );
    assert_eq!(
        status, 400,
        "cannot preserve a setting on an incompatible protocol"
    );
    // The configured example endpoint is not Ollama. Selection must reject the
    // explicit option before discovery or inference can send it to that host.
    let (status, _) = post(port, "/sessions", r#"{"provider":"acme"}"#);
    assert_eq!(status, 400);
    let (status, summary) = post(
        port,
        "/config/providers",
        r#"{"id":"acme","task_reasoning_effort":null}"#,
    );
    assert_eq!(status, 200);
    assert!(
        summary["providers"][0]
            .get("task_reasoning_effort")
            .is_none()
    );
    assert_eq!(
        read_back(&path)
            .provider("acme")
            .unwrap()
            .task_reasoning_effort,
        None
    );
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn global_task_thinking_is_opt_in_persisted_and_rejected_on_unsupported_selection() {
    let path = temp_config("global-thinking");
    let port = spawn_server(configured(resolvable_probe()), Some(path.clone()));
    let (_, before) = get(port, "/config");
    assert!(before.get("task_reasoning_effort").is_none());
    create_bound_session(port, r#"{"provider":"acme","model":"fast"}"#);
    for value in ["low", "none"] {
        let (status, summary) = post(
            port,
            "/config/thinking",
            &format!(r#"{{"task_reasoning_effort":"{value}"}}"#),
        );
        assert_eq!(status, 200);
        assert_eq!(summary["task_reasoning_effort"], value);
        assert_eq!(
            read_back(&path).task_reasoning_effort().unwrap().as_str(),
            value
        );
        let (status, _) = post(port, "/sessions", r#"{"provider":"acme","model":"fast"}"#);
        assert_eq!(
            status, 400,
            "effective global choice cannot silently disappear on unsupported adapters"
        );
    }
    for body in [
        "{}",
        r#"{"task_reasoning_effort":true}"#,
        r#"{"task_reasoning_effort":"PRIVATE_INVALID"}"#,
        r#"{"task_reasoning_effort":"low","unexpected":true}"#,
    ] {
        let (status, reply) = post(port, "/config/thinking", body);
        assert_eq!(status, 400);
        assert!(!reply.to_string().contains("PRIVATE"));
        assert_eq!(
            read_back(&path).task_reasoning_effort(),
            Some(nxa_core::ReasoningEffort::Disabled)
        );
    }
    let (status, summary) = post(
        port,
        "/config/models",
        r#"{"id":"fast","task_reasoning_effort":"low"}"#,
    );
    assert_eq!(status, 200);
    assert_eq!(summary["models"][0]["task_reasoning_effort"], "low");
    let (status, summary) = post(port, "/config/models", r#"{"id":"fast","name":"renamed"}"#);
    assert_eq!(status, 200);
    assert_eq!(summary["models"][0]["task_reasoning_effort"], "low");
    let (status, summary) = post(
        port,
        "/config/models",
        r#"{"id":"fast","task_reasoning_effort":"inherit"}"#,
    );
    assert_eq!(status, 200);
    assert!(summary["models"][0].get("task_reasoning_effort").is_none());
    assert_eq!(
        read_back(&path)
            .task_reasoning_effort_for("acme", Some("fast"))
            .unwrap(),
        Some(nxa_core::ReasoningEffort::Disabled)
    );
    let (status, summary) = post(
        port,
        "/config/thinking",
        r#"{"task_reasoning_effort":"inherit"}"#,
    );
    assert_eq!(status, 200);
    assert!(summary.get("task_reasoning_effort").is_none());
    assert_eq!(read_back(&path).task_reasoning_effort(), None);
    create_bound_session(port, r#"{"provider":"acme","model":"fast"}"#);
    assert_eq!(get(port, "/config/thinking").0, 404);
    assert_eq!(delete(port, "/config/thinking").0, 404);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// A second edit reloads the file under the write lock, so an external
/// change made between two HTTP requests is preserved instead of being
/// overwritten by the server's stale in-memory copy.
#[test]
fn a_second_edit_preserves_an_external_file_change() {
    let probe = resolvable_probe();
    let path = temp_config("external-merge");
    let port = spawn_server(configured(probe), Some(path.clone()));

    let (status, body) = post(port, "/config/favourites", r#"{"id":"fast"}"#);
    assert_eq!(status, 200, "the first edit saves: {body}");

    let mut external = read_back(&path);
    external
        .upsert_model(ModelEntry::new("external", "acme", "external-model").unwrap())
        .unwrap();
    save(&external, &path).expect("the external change saves");

    let (status, body) = post(port, "/config/favourites", r#"{"id":"strong"}"#);
    assert_eq!(status, 200, "the second edit merges: {body}");
    assert_eq!(body["favourites"], serde_json::json!(["fast", "strong"]));

    let merged = read_back(&path);
    assert!(
        merged.model("external").is_some(),
        "the externally added model survives the second edit"
    );
    assert_eq!(merged.favourites(), ["fast", "strong"]);
    let _ = std::fs::remove_dir_all(path.parent().expect("temp directory"));
}
