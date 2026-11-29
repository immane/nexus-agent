#![forbid(unsafe_code)]

//! Sessions bound to a configured provider serve the real OpenAI-compatible
//! adapter over loopback: selection is validated before any run is minted,
//! missing credentials fail without network touch, and the mock's text
//! reaches the terminal outcome. Fake sessions keep the demo script.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::Value;

use crate::support::serve_mock;

fn address(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

fn round_trip(port: u16, raw: &str) -> (u16, Value) {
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

fn get(port: u16, path: &str) -> (u16, Value) {
    round_trip(
        port,
        &format!(
            "GET {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\n\r\n",
            "a".repeat(64)
        ),
    )
}

fn configured(endpoint: &str, credential: &str) -> nexus_config::UserConfig {
    configured_protocol(
        endpoint,
        credential,
        nexus_config::ProtocolKind::ChatCompletions,
    )
}

fn configured_protocol(
    endpoint: &str,
    credential: &str,
    protocol: nexus_config::ProtocolKind,
) -> nexus_config::UserConfig {
    let mut config = nexus_config::UserConfig::default_config();
    config
        .add_provider(
            nexus_config::ProviderProfile::new_with_protocol(
                "mock",
                "Mock",
                nexus_config::AdapterKind::Direct,
                protocol,
                Some(endpoint.to_owned()),
                nexus_config::CredentialRef::env_var(credential).expect("valid"),
                "mock-model",
            )
            .expect("profile builds"),
        )
        .expect("provider admits");
    config
        .add_model(nexus_config::ModelEntry::new("m", "mock", "mock-model").expect("valid"))
        .expect("model admits");
    config
        .add_model(nexus_config::ModelEntry::new("other", "mock", "mock-model-2").expect("valid"))
        .expect("model admits");
    config
}

/// Starts the API server with the given document (in memory only).
fn spawn_server(config: nexus_config::UserConfig) -> u16 {
    spawn_server_at(config, None)
}

fn spawn_server_at(config: nexus_config::UserConfig, path: Option<std::path::PathBuf>) -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("ephemeral port binds");
    let port = listener.local_addr().expect("port known").port();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("test executor builds");
    let mut server = nexus_server::Server::new(runtime.handle().clone());
    server.set_config(config, path);
    server
        .set_auth_token(&"a".repeat(64))
        .expect("test token valid");
    let server = Arc::new(server);
    std::thread::spawn(move || {
        std::mem::forget(runtime);
        for stream in listener.incoming().flatten() {
            let server = Arc::clone(&server);
            std::thread::spawn(move || server.handle_connection(stream));
        }
    });
    port
}

fn create_session(port: u16, body: &str) -> (u16, Value) {
    post(port, "/sessions", body)
}

#[test]
fn selected_skill_reaches_only_its_run_and_missing_skill_is_refused() {
    let (base, mock) = serve_mock();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("nexus-skill-run-{}-{nonce}", std::process::id()));
    let skill = directory.join("skills/review");
    std::fs::create_dir_all(&skill).unwrap();
    let file = skill.join("SKILL.md");
    std::fs::write(
        &file,
        "---\nname: review\ndescription: Review changes\n---\nPRIVATE_SKILL_MARKER",
    )
    .unwrap();
    let port = spawn_server_at(
        configured(&base, "HOME"),
        Some(directory.join("config.json")),
    );
    let (_, bound) = create_session(port, r#"{"provider":"mock","model":"m"}"#);
    let session = bound["session"].as_str().unwrap();
    let runs = format!("/sessions/{session}/runs");
    let with_skill = r#"{"input":"Review these changes","skill_id":"user:review"}"#;
    let (status, result) = post(port, &runs, with_skill);
    assert_eq!(status, 201, "{result}");
    events_until_terminal(port, session, result["run"].as_str().unwrap());
    {
        let mut buffer = mock.request.lock().unwrap();
        let request = std::str::from_utf8(&buffer).unwrap();
        let body: Value = serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        let messages = body["messages"].as_array().unwrap();
        assert!(
            messages[0]["content"]
                .as_str()
                .unwrap()
                .contains("PRIVATE_SKILL_MARKER")
        );
        assert_eq!(messages.last().unwrap()["content"], "Review these changes");
        buffer.clear();
    }
    let (status, result) = post(port, &runs, r#"{"input":"Follow up without a skill"}"#);
    assert_eq!(status, 201, "{result}");
    events_until_terminal(port, session, result["run"].as_str().unwrap());
    assert!(
        !std::str::from_utf8(&mock.request.lock().unwrap())
            .unwrap()
            .contains("PRIVATE_SKILL_MARKER")
    );
    std::fs::remove_file(file).unwrap();
    let (status, result) = post(port, &runs, with_skill);
    assert_eq!(status, 422, "{result}");
    assert_eq!(mock.hits.load(Ordering::SeqCst), 2);
    std::fs::remove_dir_all(directory).unwrap();
}

/// Reads SSE frames until the terminal event, returning every data event.
fn events_until_terminal(port: u16, session: &str, run: &str) -> Vec<Value> {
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
    let mut buffer = Vec::new();
    let mut events = Vec::new();
    loop {
        let mut chunk = [0u8; 4096];
        let read = stream.read(&mut chunk).expect("stream reads");
        assert!(read > 0, "stream stays open until the terminal event");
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
                let terminal = event["terminal"] == true;
                events.push(event);
                if terminal {
                    return events;
                }
            }
        }
    }
}

#[test]
fn selection_is_validated_before_any_run_is_minted() {
    let (base, _) = serve_mock();
    let port = spawn_server(configured(&base, "HOME"));
    let (status, _) = create_session(port, r#"{"provider":"ghost"}"#);
    assert_eq!(status, 400);
    let (status, _) = create_session(port, r#"{"provider":"mock","model":"ghost"}"#);
    assert_eq!(status, 400);
    let (status, _) = create_session(port, r#"{"model":"m"}"#);
    assert_eq!(status, 400, "a model without its provider is rejected");
    let (status, _) = create_session(port, r#"{"provider":42}"#);
    assert_eq!(status, 400, "non-string identities are invalid");
    // Default sessions keep the demo script untouched.
    let (status, body) = create_session(port, "{}");
    assert_eq!(status, 201);
    assert!(body.get("provider").is_none());
    assert!(body.get("model").is_none());
}

#[test]
fn missing_credentials_fail_without_network_touch() {
    let (base, mock) = serve_mock();
    let port = spawn_server(configured(&base, "NEXUS_SERVER_TEST_ABSENT_ZZZ"));
    let (status, body) = create_session(port, r#"{"provider":"mock"}"#);
    assert_eq!(status, 503);
    assert_eq!(body["error"], "provider credential is unavailable");
    assert_eq!(
        mock.hits.load(Ordering::SeqCst),
        0,
        "no socket opens without a credential"
    );
}

#[test]
fn real_sessions_complete_with_mock_text_and_fake_sessions_coexist() {
    let (base, mock) = serve_mock();
    let port = spawn_server(configured(&base, "HOME"));

    let (status, body) = create_session(port, r#"{"provider":"mock","model":"m"}"#);
    assert_eq!(status, 201, "selection accepted: {body}");
    assert_eq!(body["provider"], "mock");
    assert_eq!(body["model"], "m");
    let session = body["session"].as_str().expect("session token");

    let (status, body) = post(
        port,
        &format!("/sessions/{session}/runs"),
        r#"{"input":"hello mock"}"#,
    );
    assert_eq!(status, 201, "submit accepted: {body}");
    let run = body["run"].as_str().expect("run id");

    let events = events_until_terminal(port, session, run);
    let terminal = events.last().expect("terminal event");
    assert_eq!(terminal["kind"], "run-finished");
    assert_eq!(terminal["detail"]["outcome"], "completed");
    let texts: Vec<&str> = events
        .iter()
        .filter(|event| event["kind"] == "assistant-text")
        .filter_map(|event| event["detail"]["text"].as_str())
        .collect();
    assert_eq!(texts, vec!["mock says hi"]);

    let raw = mock.request.lock().expect("request readable").clone();
    let text = String::from_utf8_lossy(&raw);
    assert!(text.starts_with("POST /v1/chat/completions HTTP/1.1"));
    assert!(text.contains("authorization: Bearer "));
    assert!(text.contains(r#""model":"mock-model""#));

    let (status, snapshot) = get(port, &format!("/sessions/{session}/snapshot?run={run}"));
    assert_eq!(status, 200);
    assert_eq!(snapshot["lifecycle"], "finalized");
    assert_eq!(snapshot["outcome"], "completed");

    // A default session in the same process still serves the demo script.
    let (status, _) = create_session(port, "{}");
    assert_eq!(status, 201);
}

#[test]
fn staged_text_files_are_session_scoped_and_reach_the_model_only_on_submit() {
    let (base, mock) = serve_mock();
    let port = spawn_server(configured(&base, "HOME"));
    let (_, first) = create_session(port, r#"{"provider":"mock","model":"m"}"#);
    let (_, second) = create_session(port, r#"{"provider":"mock","model":"m"}"#);
    let first = first["session"].as_str().unwrap();
    let second = second["session"].as_str().unwrap();
    let upload = format!("/sessions/{first}/attachments");
    let files =
        r#"{"id":"attached-1","files":[{"name":"notes.txt","text":"marker from the file"}]}"#;
    let unauthenticated = format!(
        "POST {upload} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\ncontent-length: {}\r\n\r\n{files}",
        files.len()
    );
    assert_eq!(round_trip(port, &unauthenticated).0, 401);
    assert_eq!(post(port, &upload, files).0, 201);
    assert_eq!(post(port, &upload, files).0, 201);
    let conflicting = files.replace("marker from the file", "different");
    assert_eq!(post(port, &upload, &conflicting).0, 409);
    let invalid = files.replace("notes.txt", "../notes.txt");
    assert_eq!(post(port, &upload, &invalid).0, 400);
    let too_large = files.replace("marker from the file", &"a".repeat(24 * 1024 + 1));
    assert_eq!(post(port, &upload, &too_large).0, 413);
    let submit = r#"{"input":"summarize the file","attachment_id":"attached-1","delivery":"queue","submission_id":"submit-1"}"#;
    assert_eq!(
        post(port, &format!("/sessions/{second}/runs"), submit).0,
        404
    );
    assert_eq!(mock.hits.load(Ordering::SeqCst), 0);

    let runs = format!("/sessions/{first}/runs");
    let (status, body) = post(port, &runs, submit);
    assert_eq!(status, 201, "{body}");
    let run = body["run"].as_str().unwrap();
    let events = events_until_terminal(port, first, run);
    assert_eq!(events.last().unwrap()["detail"]["outcome"], "completed");
    let (status, repeated) = post(port, &runs, submit);
    assert_eq!(status, 201, "{repeated}");
    assert_eq!(repeated["run"], run);
    let raw = mock.request.lock().unwrap();
    let raw = String::from_utf8_lossy(&raw);
    for expected in [
        "summarize the file",
        "notes.txt",
        "marker from the file",
        "reference data",
    ] {
        assert!(
            raw.contains(expected),
            "provider request contains {expected}"
        );
    }
    assert_eq!(mock.hits.load(Ordering::SeqCst), 1);
}

#[test]
fn configured_models_receive_multiple_ordered_native_image_parts_without_an_opt_in() {
    use nexus_config::ProtocolKind::*;
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aG1sAAAAASUVORK5CYII=";
    const JPEG: &str = "/9j/AAAA/9k=";
    let images = serde_json::json!([
        {"mime":"image/png","base64":PNG},
        {"mime":"image/jpeg","base64":JPEG}
    ]);
    let attachment = serde_json::json!({
        "id":"picture","files":[{"name":"notes.txt","text":"reference note"}],"images":images
    })
    .to_string();
    let url = format!("data:image/png;base64,{PNG}");
    let jpeg_url = format!("data:image/jpeg;base64,{JPEG}");
    for (protocol, key, text_type, png_part, jpeg_part) in [
        (
            ChatCompletions,
            "messages",
            "text",
            serde_json::json!({
                "type":"image_url","image_url":{"url":url}
            }),
            serde_json::json!({"type":"image_url","image_url":{"url":jpeg_url}}),
        ),
        (
            OpenAiResponses,
            "input",
            "input_text",
            serde_json::json!({
                "type":"input_image","image_url":url
            }),
            serde_json::json!({"type":"input_image","image_url":jpeg_url}),
        ),
        (
            AnthropicMessages,
            "messages",
            "text",
            serde_json::json!({
                "type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}
            }),
            serde_json::json!({
                "type":"image","source":{"type":"base64","media_type":"image/jpeg","data":JPEG}
            }),
        ),
    ] {
        let (base, mock) = serve_mock();
        let port = spawn_server(configured_protocol(&base, "HOME", protocol));
        let (status, bound) = create_session(port, r#"{"provider":"mock","model":"m"}"#);
        assert_eq!(status, 201, "{bound}");
        let session = bound["session"].as_str().unwrap();
        let route = format!("/sessions/{session}/attachments");
        let wrong_mime = attachment.replace("image/png", "image/jpeg");
        assert_eq!(post(port, &route, &wrong_mime).0, 400);
        let too_many = serde_json::json!({
            "id":"many","files":[],"images":vec![&images[0]; 5]
        })
        .to_string();
        assert_eq!(post(port, &route, &too_many).0, 400);
        assert_eq!(post(port, &route, &attachment).0, 201);
        assert_eq!(mock.hits.load(Ordering::SeqCst), 0);
        let (status, started) = post(
            port,
            &format!("/sessions/{session}/runs"),
            r#"{"input":"What color is this?","attachment_id":"picture","delivery":"queue","submission_id":"image-1"}"#,
        );
        assert_eq!(status, 201, "{started}");
        let events = events_until_terminal(port, session, started["run"].as_str().unwrap());
        assert_eq!(events.last().unwrap()["detail"]["outcome"], "completed");
        let raw = mock.request.lock().unwrap();
        let raw = std::str::from_utf8(&raw).unwrap();
        let body: Value = serde_json::from_str(raw.split_once("\r\n\r\n").unwrap().1).unwrap();
        let messages = body[key].as_array().unwrap();
        let parts = messages.last().unwrap()["content"].as_array().unwrap();
        assert_eq!(parts[0]["type"], text_type);
        let text = parts[0]["text"].as_str().unwrap();
        assert!(text.starts_with("What color is this?"));
        assert!(text.contains("notes.txt") && text.contains("reference note"));
        assert_eq!(&parts[1..], &[png_part, jpeg_part]);
    }
}

#[test]
fn ten_mib_image_reaches_provider_without_reencoding_or_replaying() {
    let encoded_len = nexus_core::provider::MAX_IMAGE_INPUT_BASE64;
    let (base, mock) = crate::support::serve_mock_with_body_limit(encoded_len + 1024 * 1024);
    let port = spawn_server(configured(&base, "HOME"));
    let (_, bound) = create_session(port, r#"{"provider":"mock","model":"m"}"#);
    let session = bound["session"].as_str().unwrap();
    let route = format!("/sessions/{session}/attachments");
    let runs = format!("/sessions/{session}/runs");
    // A wire fixture with a JPEG signature; neither Nexus nor the mock decodes pixels.
    let prefix = format!("/9j/{}", "A".repeat(encoded_len - 6));
    let attachment = |encoded: &str| {
        serde_json::json!({
            "id":"picture","files":[],"image":{"mime":"image/jpeg","base64":encoded}
        })
        .to_string()
    };
    assert_eq!(
        post(port, &route, &attachment(&format!("{prefix}A="))).0,
        400
    );
    let exact = format!("{prefix}==");
    assert_eq!(post(port, &route, &attachment(&exact)).0, 201);
    let (status, started) = post(
        port,
        &runs,
        r#"{"input":"See image","attachment_id":"picture"}"#,
    );
    assert_eq!(status, 201, "{started}");
    let events = events_until_terminal(port, session, started["run"].as_str().unwrap());
    assert_eq!(events.last().unwrap()["detail"]["outcome"], "completed");
    {
        let raw = mock.request.lock().unwrap();
        let (_, body) = std::str::from_utf8(&raw)
            .unwrap()
            .split_once("\r\n\r\n")
            .unwrap();
        let body: Value = serde_json::from_str(body).unwrap();
        let url =
            body["messages"].as_array().unwrap().last().unwrap()["content"][1]["image_url"]["url"]
                .as_str()
                .unwrap();
        assert!(url.strip_prefix("data:image/jpeg;base64,") == Some(exact.as_str()));
    }
    mock.request.lock().unwrap().clear();
    let (status, started) = post(port, &runs, r#"{"input":"Follow up without a file"}"#);
    assert_eq!(status, 201, "{started}");
    let events = events_until_terminal(port, session, started["run"].as_str().unwrap());
    assert_eq!(events.last().unwrap()["detail"]["outcome"], "completed");
    let raw = mock.request.lock().unwrap();
    let raw = std::str::from_utf8(&raw).unwrap();
    assert!(!raw.contains("data:image/"));
    assert!(raw.contains("Image attachment: image/jpeg; bytes not retained"));
}

#[test]
fn bound_sessions_route_all_configured_protocols_to_their_native_endpoint() {
    for (protocol, path, auth) in [
        (
            nexus_config::ProtocolKind::ChatCompletions,
            "/v1/chat/completions",
            "authorization: bearer ",
        ),
        (
            nexus_config::ProtocolKind::OpenAiResponses,
            "/v1/responses",
            "authorization: bearer ",
        ),
        (
            nexus_config::ProtocolKind::AnthropicMessages,
            "/v1/messages",
            "x-api-key: ",
        ),
    ] {
        let (base, mock) = serve_mock();
        let port = spawn_server(configured_protocol(&base, "HOME", protocol));
        let (status, created) = create_session(port, r#"{"provider":"mock","model":"m"}"#);
        assert_eq!(status, 201, "selection accepted: {created}");
        let session = created["session"].as_str().expect("session token");
        let (status, submitted) = post(
            port,
            &format!("/sessions/{session}/runs"),
            r#"{"input":"hello mock"}"#,
        );
        assert_eq!(status, 201, "submit accepted: {submitted}");
        let run = submitted["run"].as_str().expect("run id");
        let events = events_until_terminal(port, session, run);
        assert_eq!(
            events.last().expect("terminal event")["detail"]["outcome"],
            "completed",
            "protocol {protocol:?} failed: {:?}",
            events.last()
        );
        let texts: Vec<&str> = events
            .iter()
            .filter(|event| event["kind"] == "assistant-text")
            .filter_map(|event| event["detail"]["text"].as_str())
            .collect();
        assert_eq!(texts, ["mock says hi"]);
        let request = String::from_utf8_lossy(&mock.request.lock().expect("request readable"))
            .to_ascii_lowercase();
        assert!(request.starts_with(&format!("post {path} http/1.1")));
        assert!(
            request.contains(auth),
            "protocol {protocol:?} request: {request}"
        );
        if protocol == nexus_config::ProtocolKind::AnthropicMessages {
            assert!(request.contains("anthropic-version: 2023-06-01"));
        }
    }
}
