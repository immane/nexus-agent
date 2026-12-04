//! Test the actual Server executable using only synthetic data and loopback.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const WAIT: Duration = Duration::from_secs(15);
const SERVER: &str = env!("CARGO_BIN_EXE_nxa-server");

#[test]
fn native_server_serves_embedded_web_and_ntfs_read_only() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let checkout = fixture.root.join("checkout");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>"#;
    fs::write(checkout.join("synthetic.svg"), svg)?;
    fs::write(checkout.join(".env"), "synthetic protected file")?;
    fs::write(fixture.root.join("outside.svg"), svg)?;
    fs::hard_link(fixture.root.join("outside.svg"), checkout.join("alias.svg"))?;
    let launched = fixture
        .command()
        .args(["--tools", "real", "--strict-tools", "--network", "enabled"])
        .arg("--tools-root")
        .arg(fixture.root.join("checkout"))
        .stderr(Stdio::piped())
        .spawn()?;
    let mut child = ServerChild(launched);
    let port = child.port();

    assert_eq!(request(port, "GET", "/health", false, None)?.0, 200);
    let (status, html) = request(port, "GET", "/", false, None)?;
    assert_eq!(status, 200);
    assert!(html.contains("app.js"));
    assert_eq!(request(port, "GET", "/assets/app.js", false, None)?.0, 200);
    assert_eq!(request(port, "GET", "/projects", false, None)?.0, 401);
    // The standalone read-only server never accepts an API key for storage.
    let provider_edit = json!({"id": "synthetic", "api_token": "synthetic-unused-key"});
    assert_eq!(
        request(
            port,
            "POST",
            "/config/providers",
            false,
            Some(&provider_edit)
        )?
        .0,
        401
    );
    assert_eq!(
        request(
            port,
            "POST",
            "/config/providers",
            true,
            Some(&provider_edit)
        )?
        .0,
        501
    );
    let projects = json_request(port, "GET", "/projects", 200, None)?;
    assert_eq!(projects["mode"], "windows-read-only");
    assert_eq!(projects["default"]["id"], "default");
    assert_eq!(projects["writable_helpers"], false);
    assert!(projects["network_access"].is_null());
    for path in ["/skills", "/plugins"] {
        assert_eq!(request(port, "GET", path, true, None)?.0, 501);
    }
    assert_eq!(
        request(port, "POST", "/projects", true, Some(&json!({})))?.0,
        501
    );

    let session = json_request(
        port,
        "POST",
        "/sessions",
        201,
        Some(&json!({"project":"default","delegation":true})),
    )?;
    assert_eq!(session["delegation"], false);
    let session = session["session"].as_str().unwrap();
    assert_session_identity(session);
    let files = "/projects/default/files";
    let image = format!("/sessions/{session}/project-image");
    assert_eq!(
        request(port, "POST", files, false, Some(&json!({})))?.0,
        401
    );
    let entries = json_request(
        port,
        "POST",
        files,
        200,
        Some(&json!({ "query": "SYNTHETIC" })),
    )?;
    assert_eq!(
        entries["items"],
        json!([{ "name":"synthetic.svg", "directory": false }])
    );
    let hidden = json_request(port, "POST", files, 200, Some(&json!({ "query": ".env" })))?;
    assert_eq!(hidden["items"], json!([]));
    for path in ["../outside.svg", "alias.svg"] {
        assert_eq!(
            request(port, "POST", &image, true, Some(&json!({ "path": path })))?.0,
            404
        );
    }
    let (status, content) = request(
        port,
        "POST",
        &image,
        true,
        Some(&json!({ "path": "synthetic.svg" })),
    )?;
    assert_eq!(status, 200);
    assert_eq!(content, svg);
    let second = json_request(
        port,
        "POST",
        "/sessions",
        201,
        Some(&json!({"project":"default"})),
    )?;
    let second = second["session"].as_str().unwrap();
    assert_session_identity(second);
    assert_ne!(session, second);
    let task = json_request(
        port,
        "POST",
        &format!("/sessions/{session}/runs"),
        201,
        Some(&json!({"input":"Run the synthetic demo."})),
    )?;
    let run = task["run"].as_str().unwrap();
    let (status, body) = request(
        port,
        "GET",
        &format!("/sessions/{session}/runs/{run}/events"),
        true,
        None,
    )?;
    assert_eq!(status, 200);
    let events: Vec<Value> = body
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|item| serde_json::from_str(item).unwrap())
        .collect();
    assert!(events.iter().any(|event| event["kind"] == "run-finished"));
    assert!(
        !events
            .iter()
            .any(|event| event["kind"] == "approval-required")
    );
    assert!(body.contains("synthetic-native-ntfs-read"));
    assert!(!fixture.root.join("checkout").join("b").try_exists()?);
    assert!(!fixture.root.join("config.json").try_exists()?);
    assert!(!fixture.root.join("projects.json").try_exists()?);
    Ok(())
}

fn assert_session_identity(id: &str) {
    let hex = id.strip_prefix("sess-web-").expect("session ID prefix");
    assert_eq!(hex.len(), 32);
    assert!(
        hex.bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    );
}

#[test]
fn unavailable_modes_fail_before_listening() -> io::Result<()> {
    let fixture = Fixture::new()?;
    for (flags, expected) in [
        (
            ["--tools", "real"],
            "Windows real tools require --tools real --strict-tools",
        ),
        (
            ["--session-store", "not-created"],
            "--session-store is unavailable",
        ),
    ] {
        let (code, stderr) = refused(fixture.command().args(flags))?;
        assert_eq!(code, Some(2));
        assert!(stderr.contains(expected));
        assert!(!fixture.root.join("not-created").try_exists()?);
    }
    let (code, stderr) = refused(
        fixture
            .command()
            .args(["--tools", "real", "--strict-tools", "--tools-root"])
            .arg(fixture.root.join("profile")),
    )?;
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.contains("Windows project contains or is the user profile root"),
        "{stderr}"
    );
    Ok(())
}

#[cfg(feature = "windows-beta")]
#[test]
fn beta_refuses_fake_tools_and_a_missing_startup_project_without_fetching() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let mut fake = fixture.command();
    fake.args(["--windows-beta", "--tools", "fake"]);
    let mut no_root = fixture.command();
    no_root.args(["--windows-beta", "--tools", "real", "--strict-tools"]);
    for command in [&mut fake, &mut no_root] {
        let (code, stderr) = refused(command)?;
        assert_eq!(code, Some(2));
        assert!(stderr.contains("Windows Beta requires --tools real --strict-tools"));
    }
    Ok(())
}

#[cfg(feature = "windows-beta")]
#[test]
fn missing_explicit_beta_provider_document_does_not_fall_back_to_demo() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let (code, stderr) = refused(
        fixture
            .command()
            .args([
                "--windows-beta",
                "--tools",
                "real",
                "--strict-tools",
                "--tools-root",
            ])
            .arg(fixture.root.join("checkout")),
    )?;
    assert_eq!(code, Some(1));
    assert!(stderr.contains("explicit Windows provider document was not found"));
    assert!(!fixture.root.join("config.json").try_exists()?);
    Ok(())
}

#[test]
fn desktop_handoff_reports_owned_ephemeral_port_and_one_use_auth() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let launched = fixture
        .desktop_command()
        .args(["--tools", "fake"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut child = ServerChild(launched);
    child.0.stdin.take().unwrap().write_all(TOKEN.as_bytes())?;
    let stdout = child.0.stdout.take().unwrap();
    let (ready, wait) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut line = String::new();
        let result = BufReader::new(stdout)
            .take(64)
            .read_line(&mut line)
            .map(|_| line);
        let _ = ready.send(result);
    });
    let line = wait.recv_timeout(WAIT).expect("desktop acknowledgement")?;
    let port = line
        .strip_prefix("NXA_DESKTOP_READY_V1 ")
        .and_then(|suffix| suffix.strip_suffix('\n'))
        .and_then(|number| number.parse::<u16>().ok())
        .filter(|&port| port != 0)
        .expect("only the ephemeral port appears in the ready record");
    let code = "c".repeat(64);
    let credential = json!({"code": code});
    assert_eq!(
        request(
            port,
            "POST",
            "/desktop-login/issue",
            false,
            Some(&credential)
        )?
        .0,
        401
    );
    assert_eq!(
        request(
            port,
            "POST",
            "/desktop-login/issue",
            true,
            Some(&credential)
        )?
        .0,
        204
    );
    let (status, body) = request(port, "POST", "/desktop-login", false, Some(&credential))?;
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_str::<Value>(&body)?["token"], TOKEN);
    assert_ne!(
        request(port, "POST", "/desktop-login", false, Some(&credential))?.0,
        200
    );
    Ok(())
}

#[test]
fn desktop_handoff_refuses_a_fixed_port() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let (status, stderr) = refused(fixture.desktop_command().args(["--port", "8471"]))?;
    assert_eq!(status, Some(2));
    assert!(stderr.contains("handoff requires an ephemeral port and private stdin credential"));
    Ok(())
}

#[test]
fn desktop_handoff_refuses_a_missing_private_credential() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let (status, stderr) = refused(&mut fixture.desktop_command())?;
    assert_eq!(status, Some(1));
    assert!(stderr.contains("handoff credential is missing or invalid"));
    Ok(())
}

fn refused(command: &mut Command) -> io::Result<(Option<i32>, String)> {
    let mut child = ServerChild(command.stderr(Stdio::piped()).spawn()?);
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if let Some(status) = child.0.try_wait()? {
            let mut stderr = String::new();
            child.0.stderr.take().unwrap().read_to_string(&mut stderr)?;
            return Ok((status.code(), stderr));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("unsupported startup did not exit");
}

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> io::Result<Self> {
        let serial = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let root = std::env::temp_dir().join(format!(
            "nxa-server-native-{}-{}",
            std::process::id(),
            serial.as_nanos()
        ));
        fs::create_dir(&root)?;
        let fixture = Self { root };
        // Known Folder lookup may expand %USERPROFILE% to this synthetic
        // profile. Give it an existing Local AppData directory without
        // creating any managed nxa state.
        fs::create_dir_all(fixture.root.join(r"profile\AppData\Local"))?;
        let checkout = fixture.root.join("checkout");
        fs::create_dir(&checkout)?;
        fs::write(checkout.join("a"), b"synthetic-native-ntfs-read")?;
        fs::write(fixture.root.join("base.jsonc"), r#"{"revision":1}"#)?;
        Ok(fixture)
    }

    fn base_command(&self) -> Command {
        let mut command = Command::new(SERVER);
        command
            .current_dir(&self.root)
            .env("USERPROFILE", self.root.join("profile"))
            .env("LOCALAPPDATA", self.root.join(r"profile\AppData\Local"))
            .env_remove("NXA_DESKTOP_LAUNCHER")
            .env_remove("NXA_WINDOWS_DESKTOP_HANDOFF")
            .args(["--port", "0"])
            .arg("--config")
            .arg(self.root.join("config.json"))
            .arg("--base-config")
            .arg(self.root.join("base.jsonc"))
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        command
    }

    fn command(&self) -> Command {
        let mut command = self.base_command();
        command
            .env("NXA_NATIVE_SERVER_TEST_TOKEN", TOKEN)
            .args(["--auth-token-env", "NXA_NATIVE_SERVER_TEST_TOKEN"]);
        command
    }

    fn desktop_command(&self) -> Command {
        let mut command = self.base_command();
        command.env("NXA_WINDOWS_DESKTOP_HANDOFF", "1");
        command
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct ServerChild(Child);

impl ServerChild {
    fn port(&mut self) -> u16 {
        let stderr = self.0.stderr.take().unwrap();
        let (ready, wait) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(port) = line
                    .strip_prefix("nxa-server: embedded web client at http://127.0.0.1:")
                    .and_then(|suffix| suffix.strip_suffix('/'))
                    .and_then(|port| port.parse::<u16>().ok())
                {
                    let _ = ready.try_send(port);
                } else {
                    eprintln!("{line}");
                }
            }
        });
        wait.recv_timeout(WAIT).expect("server did not start")
    }
}

impl Drop for ServerChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn json_request(
    port: u16,
    method: &str,
    path: &str,
    expected: u16,
    body: Option<&Value>,
) -> io::Result<Value> {
    let (status, text) = request(port, method, path, true, body)?;
    assert_eq!(status, expected, "{path}: {text}");
    Ok(serde_json::from_str(&text)?)
}

fn request(
    port: u16,
    method: &str,
    path: &str,
    authenticated: bool,
    body: Option<&Value>,
) -> io::Result<(u16, String)> {
    let mut stream = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), WAIT)?;
    stream.set_read_timeout(Some(WAIT))?;
    stream.set_write_timeout(Some(WAIT))?;
    let body = body.map_or_else(String::new, Value::to_string);
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n",
        body.len()
    )?;
    if authenticated {
        write!(stream, "Authorization: Bearer {TOKEN}\r\n")?;
    }
    write!(stream, "\r\n{body}")?;
    let mut text = String::new();
    stream.read_to_string(&mut text)?;
    let (headers, body) = text.split_once("\r\n\r\n").expect("HTTP response framing");
    let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    Ok((status, body.to_owned()))
}
