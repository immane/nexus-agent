#![forbid(unsafe_code)]

//! Startup failure exits over the real binary: configuration validation,
//! invalid operational settings, container selection, a locked session store,
//! and a port already in use.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Fixture {
    directory: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "nxa-server-startup-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        Self { directory }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }

    fn valid_config(&self) -> PathBuf {
        let path = self.path("config.json");
        nxa_config::save(&nxa_config::UserConfig::default_config(), &path).unwrap();
        path
    }

    fn base_config(&self, contents: &str) -> PathBuf {
        let path = self.path("base.jsonc");
        std::fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn run(config: &Path, base: &Path, extra: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nxa-server"));
    command
        .arg("--config")
        .arg(config)
        .arg("--base-config")
        .arg(base)
        .args(extra)
        .env_remove("NXA_CONFIG")
        .env_remove("NXA_BASE_CONFIG")
        .env_remove("NXA_DESKTOP_LAUNCHER")
        .env_remove("NXA_WINDOWS_DESKTOP_HANDOFF");
    command.output().unwrap()
}

#[test]
fn check_config_reports_success_on_stdout() {
    let fixture = Fixture::new("check-valid");
    let config = fixture.valid_config();
    let base = fixture.base_config(r#"{"revision":1}"#);
    let output = run(&config, &base, &["--check-config"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"Configuration is valid.\n");
    assert!(output.stderr.is_empty());
}

#[test]
fn invalid_configuration_reports_the_path_and_exits_one() {
    let fixture = Fixture::new("check-invalid");
    let config = fixture.path("config.json");
    std::fs::write(&config, "not-json").unwrap();
    let base = fixture.base_config(r#"{"revision":1}"#);
    let output = run(&config, &base, &["--check-config"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        format!(
            "nxa-server: [config] configuration is invalid ({})\n",
            config.display()
        )
    );
}

#[test]
fn invalid_operational_settings_exit_two() {
    let fixture = Fixture::new("settings");
    let config = fixture.valid_config();
    let base = fixture
        .base_config(r#"{"revision":1,"defaults":{"runtime":{"max_tool_calls_per_run":0}}}"#);
    let output = run(&config, &base, &[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "nxa-server: invalid operational settings ([config] runtime settings are invalid)\n"
    );
}

#[cfg(feature = "container")]
#[test]
fn container_image_without_a_sha256_digest_exits_two() {
    let fixture = Fixture::new("container-digest");
    let config = fixture.valid_config();
    let base = fixture.base_config(r#"{"revision":1}"#);
    let output = run(
        &config,
        &base,
        &[
            "--tools",
            "real",
            "--execution",
            "container",
            "--gateway-image",
            "gateway:latest",
            "--container-image",
            "worker@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "nxa-server: container images must use immutable sha256 digests\n"
    );
}

#[cfg(unix)]
#[test]
fn a_locked_session_store_exits_one() {
    let fixture = Fixture::new("locked-store");
    let config = fixture.valid_config();
    let base = fixture.base_config(r#"{"revision":1}"#);
    let store = fixture.path("store");
    let _owner = nxa_session::FileSessionStore::open(&store).unwrap();
    let output = run(
        &config,
        &base,
        &["--session-store", store.to_str().unwrap()],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "nxa-server: cannot open session store\n"
    );
}

#[test]
fn an_occupied_port_exits_one() {
    let fixture = Fixture::new("occupied-port");
    let config = fixture.valid_config();
    let base = fixture.base_config(r#"{"revision":1}"#);
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let output = run(&config, &base, &["--port", &port.to_string()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with(&format!("nxa-server: cannot bind 127.0.0.1:{port} (")),
        "{stderr}"
    );
    assert!(stderr.ends_with(")\n"), "{stderr}");
}
