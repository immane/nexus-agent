use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nxa_config::ToolsSettings;
use nxa_core::{
    ApprovedScope, CallId, CancellationToken, EffectState, ExecutionStatus, M0_REVISION,
    NormalizedArgs, RunId, ToolAccess, ToolCall, ToolContext, ToolId, ToolOutcome,
    ToolRegistration, TurnId,
};
use nxa_windows::ntfs::BoundRoot;
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, GetShortPathNameW};

const FIXTURE: &str = "NXA_WINDOWS_READ_FIXTURE";
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("Windows project fixture cleanup failed: {error}");
        }
    }
}

// Each child has a synthetic profile and Local AppData. Known Folder
// lookup can expand USERPROFILE, so materialize the expected path as well.
fn fixture(case: &str, run: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    if let Some(path) = std::env::var_os(FIXTURE) {
        let path = Path::new(&path);
        let home = path.join("home");
        let app_data = home.join("AppData");
        let local = app_data.join("Local");
        for dir in [path, &home, &app_data, &local] {
            let metadata = fs::symlink_metadata(dir)?;
            if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            {
                return Err(io::Error::other("invalid Windows fixture directory"));
            }
        }
        if path.parent() != Some(std::env::temp_dir().as_path())
            || !path
                .file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.starts_with("nxa-read-"))
            || std::env::var_os("USERPROFILE").as_deref() != Some(home.as_os_str())
            || std::env::var_os("LOCALAPPDATA").as_deref() != Some(local.as_os_str())
            || fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?.len() != 1
            || fs::read_dir(&home)?.collect::<io::Result<Vec<_>>>()?.len() != 1
            || fs::read_dir(&app_data)?
                .collect::<io::Result<Vec<_>>>()?
                .len()
                != 1
            || fs::read_dir(&local)?.next().is_some()
        {
            return Err(io::Error::other(
                "Windows fixture is not fresh and disposable",
            ));
        }
        return run(path);
    }
    let temp = std::env::temp_dir().join(format!(
        "nxa-read-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&temp)?;
    let temp = Temp(temp);
    let home = temp.0.join("home");
    let local = home.join(r"AppData\Local");
    fs::create_dir_all(&local)?;
    let output = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            &format!("windows_project::{case}"),
            "--nocapture",
        ])
        .env(FIXTURE, &temp.0)
        .env("USERPROFILE", &home)
        .env("LOCALAPPDATA", &local)
        .env("TMP", std::env::temp_dir())
        .env("TEMP", std::env::temp_dir())
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    print!("{stdout}");
    eprint!("{stderr}");
    assert!(output.status.success() && stdout.contains("1 passed; 0 failed"));
    Ok(())
}

fn tools(root: &Path) -> Vec<ToolRegistration> {
    nxa_tools::project_read_tools(root, &ToolsSettings::default()).unwrap()
}

fn context(budget: usize) -> ToolContext {
    ToolContext::new(
        budget,
        Duration::ZERO,
        false,
        ApprovedScope::new("read:test").unwrap(),
    )
    .unwrap()
}

fn execute(
    tools: &[ToolRegistration],
    name: &str,
    args: serde_json::Value,
    context: &ToolContext,
) -> ToolOutcome {
    let tool = ToolId::new(name, M0_REVISION).unwrap();
    let port = tools
        .iter()
        .find(|registered| registered.port().describe().id() == &tool)
        .unwrap();
    let call = ToolCall::new(
        RunId::new("run-1").unwrap(),
        TurnId::new("turn-1").unwrap(),
        CallId::new("call-1").unwrap(),
        tool,
        NormalizedArgs::new(&args.to_string()).unwrap(),
    );
    port.port().execute(&call, context)
}

fn call(tools: &[ToolRegistration], name: &str, path: &str) -> ToolOutcome {
    execute(
        tools,
        name,
        serde_json::json!({"path": path}),
        &context(1024),
    )
}

fn assert_denied(outcome: ToolOutcome) {
    assert_eq!(
        outcome.status(),
        ExecutionStatus::Denied,
        "{}",
        outcome.content()
    );
    assert_eq!(outcome.effect(), EffectState::NotStarted);
    assert_eq!(outcome.content(), "project path is unavailable");
}

#[test]
fn registered_read_and_list_return_bounded_complete_output() -> io::Result<()> {
    fixture(
        "registered_read_and_list_return_bounded_complete_output",
        |base| {
            let project = base.join("project");
            fs::create_dir_all(project.join("Folder"))?;
            fs::write(project.join("Notes.txt"), "A猫 B tail")?;
            fs::write(project.join(r"Folder\Child.txt"), b"visible")?;
            fs::write(
                project.join(r"Folder\N0000001.NXA"),
                b"internal stage fixture",
            )?;
            let tools = tools(&project);
            assert_eq!(tools.len(), 2);
            assert!(tools.iter().all(|tool| tool.access() == ToolAccess::Read));
            let page = execute(
                &tools,
                "host_read",
                serde_json::json!({"path":"notes.txt","limit":4}),
                &context(100),
            );
            assert_eq!(
                page.status(),
                ExecutionStatus::Succeeded,
                "{}",
                page.content()
            );
            assert_eq!(page.effect(), EffectState::KnownNotApplied);
            assert!(page.is_truncated());
            assert_eq!(page.content(), "[more; next_offset=4]\nA猫");
            let rest = execute(
                &tools,
                "host_read",
                serde_json::json!({"path":"Notes.txt","offset":4}),
                &context(100),
            );
            assert_eq!(rest.content(), " B tail");
            let listing = call(&tools, "host_list", ".");
            assert_eq!(
                listing.status(),
                ExecutionStatus::Succeeded,
                "{}",
                listing.content()
            );
            assert_eq!(listing.content(), "Folder/\nNotes.txt\n");
            let nested = call(&tools, "host_list", "folder");
            assert_eq!(nested.status(), ExecutionStatus::Succeeded);
            assert_eq!(nested.content(), "Child.txt\n");
            assert_denied(call(&tools, "host_read", r"Folder\N0000001.NXA"));
            let cut = execute(
                &tools,
                "host_list",
                serde_json::json!({"path":"."}),
                &context(8),
            );
            assert_eq!(cut.content(), "Folder/\n");
            assert!(cut.is_truncated());

            let settings = ToolsSettings {
                list_entry_limit: 1,
                ..ToolsSettings::default()
            };
            let limited = nxa_tools::project_read_tools(&project, &settings).unwrap();
            let listing = call(&limited, "host_list", ".");
            assert_eq!(listing.status(), ExecutionStatus::Succeeded);
            assert_eq!(listing.content().lines().count(), 1);
            assert!(listing.is_truncated());
            Ok(())
        },
    )
}

#[test]
fn protected_names_and_object_aliases_are_denied_or_hidden() -> io::Result<()> {
    fixture(
        "protected_names_and_object_aliases_are_denied_or_hidden",
        |base| {
            let home = base.join("home");
            fs::create_dir_all(home.join(".CONFIG").join("GH"))?;
            fs::write(home.join(r".CONFIG\GH\synthetic.txt"), b"private fixture")?;
            fs::write(home.join(".ENV.PRODUCTION"), b"private fixture")?;
            fs::hard_link(home.join(".ENV.PRODUCTION"), home.join("Alias.txt"))?;
            fs::write(home.join("Ordinary.txt"), b"visible")?;
            let tools = tools(&home);
            assert_eq!(
                call(&tools, "host_read", "ordinary.txt").content(),
                "visible"
            );
            for path in [".env.production", "ALIAS.txt", r".config\gh\synthetic.txt"] {
                assert_denied(call(&tools, "host_read", path));
            }
            assert_denied(call(&tools, "host_list", r".config\gh"));
            let listing = call(&tools, "host_list", ".");
            assert_eq!(listing.content(), ".CONFIG/\nAppData/\nOrdinary.txt\n");
            let nested = call(&tools, "host_list", ".config");
            assert_eq!(nested.status(), ExecutionStatus::Succeeded);
            assert_eq!(nested.content(), "");

            Ok(())
        },
    )
}

#[test]
fn protected_short_alias_is_denied_when_available() -> io::Result<()> {
    fixture("protected_short_alias_is_denied_when_available", |base| {
        let project = base.join("project");
        fs::create_dir(&project)?;
        let target = project.join(".ENV.DEVELOPMENT");
        fs::write(&target, b"single-link private fixture")?;
        let tools = tools(&project);
        assert_denied(call(&tools, "host_read", ".ENV.DEVELOPMENT"));
        if let Some(alias) = distinct_short_leaf(&target)? {
            let root = BoundRoot::open(&project)?;
            let opened = root.open_file(Path::new(&alias))?;
            assert_eq!(opened.actual_path()?.as_os_str(), ".ENV.DEVELOPMENT");
            assert!(opened.stamp()?.has_single_link());
            assert_denied(call(&tools, "host_read", alias.to_str().unwrap()));
            eprintln!("protected 8.3 alias: PASS");
        } else {
            eprintln!("protected 8.3 alias: BLOCKED (volume has no distinct short name)");
        }
        Ok(())
    })
}

#[test]
fn root_inside_protected_home_directory_is_denied() -> io::Result<()> {
    fixture("root_inside_protected_home_directory_is_denied", |base| {
        let project = base.join(r"home\.sSh\project");
        fs::create_dir_all(&project)?;
        fs::write(project.join("Note.txt"), b"private fixture")?;
        let tools = tools(&project);
        assert_denied(call(&tools, "host_read", "Note.txt"));
        assert_denied(call(&tools, "host_list", "."));
        Ok(())
    })
}

#[test]
fn rejects_junction_traversal_and_hides_the_entry() -> io::Result<()> {
    fixture("rejects_junction_traversal_and_hides_the_entry", |base| {
        let project = base.join("project");
        fs::create_dir(&project)?;
        fs::create_dir(base.join("outside"))?;
        fs::write(base.join(r"outside\sentinel.txt"), b"private fixture")?;
        fs::write(project.join("ordinary.txt"), b"visible")?;
        junction(&project, "portal", r"..\outside")?;
        let tools = tools(&project);
        assert_denied(call(&tools, "host_read", r"portal\sentinel.txt"));
        assert_denied(call(&tools, "host_list", "portal"));
        assert_eq!(call(&tools, "host_list", ".").content(), "ordinary.txt\n");
        fs::remove_dir(project.join("portal"))?;
        Ok(())
    })
}

#[test]
fn a_protected_reparse_target_fails_closed_without_resolving_it() -> io::Result<()> {
    fixture(
        "a_protected_reparse_target_fails_closed_without_resolving_it",
        |base| {
            let project = base.join("project");
            fs::create_dir_all(project.join("ordinary"))?;
            fs::write(project.join(r"ordinary\sentinel.txt"), b"private fixture")?;
            junction(&project, ".env", "ordinary")?;
            let tools = tools(&project);
            assert_denied(call(&tools, "host_read", r"ordinary\sentinel.txt"));
            assert_denied(call(&tools, "host_list", "."));
            fs::remove_dir(project.join(".env"))?;
            Ok(())
        },
    )
}

#[test]
fn rebinding_project_or_profile_to_a_new_object_fails_closed() -> io::Result<()> {
    fixture(
        "rebinding_project_or_profile_to_a_new_object_fails_closed",
        |base| {
            let home = base.join("home");
            let project = base.join("project");
            fs::create_dir(&project)?;
            fs::write(project.join("note.txt"), b"original project")?;
            let registered = tools(&project);
            assert_eq!(
                call(&registered, "host_read", "note.txt").content(),
                "original project"
            );
            fs::rename(&project, base.join("old-project"))?;
            fs::create_dir(&project)?;
            fs::write(project.join("note.txt"), b"unapproved project")?;
            assert_denied(call(&registered, "host_read", "note.txt"));

            let fresh = tools(&project);
            fs::rename(&home, base.join("old-home"))?;
            fs::create_dir(&home)?;
            assert_denied(call(&fresh, "host_list", "."));
            Ok(())
        },
    )
}

#[test]
fn malformed_paths_and_inactive_calls_do_not_disclose_content() -> io::Result<()> {
    fixture(
        "malformed_paths_and_inactive_calls_do_not_disclose_content",
        |base| {
            fs::write(base.join("file.txt"), b"synthetic contents")?;
            fs::write(base.join("binary"), [0xff])?;
            let tools = tools(base);
            for path in [
                r"..\file.txt",
                r"C:\file.txt",
                r"\\server\share",
                "file.txt:stream",
                "NUL.txt",
            ] {
                assert_denied(call(&tools, "host_read", path));
            }
            assert_eq!(
                call(&tools, "host_read", "binary").status(),
                ExecutionStatus::Failed
            );
            let bad_page = execute(
                &tools,
                "host_read",
                serde_json::json!({"path":"file.txt","offset":1.5}),
                &context(100),
            );
            assert_eq!(bad_page.status(), ExecutionStatus::Failed);
            let token = CancellationToken::new();
            token.cancel();
            let cancelled =
                context(100).with_control(token, Instant::now() + Duration::from_secs(30));
            let result = execute(
                &tools,
                "host_read",
                serde_json::json!({"path":"file.txt"}),
                &cancelled,
            );
            assert_eq!(result.status(), ExecutionStatus::Cancelled);
            let expired = context(100).with_control(
                CancellationToken::new(),
                Instant::now() - Duration::from_secs(1),
            );
            let result = execute(
                &tools,
                "host_list",
                serde_json::json!({"path":"."}),
                &expired,
            );
            assert_eq!(result.status(), ExecutionStatus::Failed);
            assert_eq!(result.content(), "tool deadline exceeded");
            Ok(())
        },
    )
}

#[cfg(feature = "windows-exec-beta")]
#[test]
fn approved_creation_never_overwrites_or_follows_redirects() -> io::Result<()> {
    fixture(
        "approved_creation_never_overwrites_or_follows_redirects",
        |base| {
            let project = base.join("project");
            fs::create_dir_all(project.join("notes"))?;
            fs::create_dir(base.join("outside"))?;
            fs::write(base.join(r"outside\sentinel.txt"), b"outside")?;
            fs::hard_link(
                base.join(r"outside\sentinel.txt"),
                project.join("linked.txt"),
            )?;
            junction(&project, "redirect", r"..\outside")?;
            let registered = nxa_tools::windows_workspace_create_tool(&project).unwrap();
            assert_eq!(registered.access(), ToolAccess::Mutation);
            let tools = [registered];
            let run = RunId::new("run-1").unwrap();
            let session = nxa_core::SessionId::new("fixture").unwrap();
            let context = |scope: &str, token| {
                ToolContext::new(
                    1024,
                    Duration::ZERO,
                    false,
                    ApprovedScope::new(scope).unwrap(),
                )
                .unwrap()
                .with_control(token, Instant::now() + Duration::from_secs(30))
                .with_source_scope(session.clone(), run.clone())
            };
            let attempt = |path, ctx: ToolContext| {
                execute(
                    &tools,
                    "host_write",
                    serde_json::json!({"path":path,"content":"new text\n"}),
                    &ctx,
                )
            };
            assert_denied(attempt(
                "notes/new.txt",
                context("path:another.txt", CancellationToken::new()),
            ));
            let cancelled = CancellationToken::new();
            cancelled.cancel();
            assert_eq!(
                attempt("notes/new.txt", context("path:notes/new.txt", cancelled)).status(),
                ExecutionStatus::Cancelled
            );
            assert!(!project.join("notes/new.txt").exists());
            let applied = attempt(
                "notes/new.txt",
                context("path:notes/new.txt", CancellationToken::new()),
            );
            assert_eq!(applied.status(), ExecutionStatus::Succeeded, "{applied:?}");
            assert_eq!(applied.effect(), EffectState::KnownApplied);
            assert_eq!(fs::read(project.join("notes/new.txt"))?, b"new text\n");
            for path in ["notes/NEW.txt", ".ENV", "linked.txt", "redirect/new.txt"] {
                let refused = attempt(
                    path,
                    context(&format!("path:{path}"), CancellationToken::new()),
                );
                assert_eq!(
                    refused.status(),
                    ExecutionStatus::Denied,
                    "{path}: {refused:?}"
                );
            }
            assert!(!project.join(".env").exists());
            assert!(!base.join("outside/new.txt").exists());
            assert_eq!(fs::read(base.join("outside/sentinel.txt"))?, b"outside");
            assert_eq!(fs::read_dir(project.join("notes"))?.count(), 1);
            fs::remove_dir(project.join("redirect"))?;
            Ok(())
        },
    )
}

#[cfg(feature = "windows-exec-beta")]
#[test]
fn workspace_search_is_bounded_and_omits_protected_entries() -> io::Result<()> {
    fixture(
        "workspace_search_is_bounded_and_omits_protected_entries",
        |base| {
            let project = base.join("project");
            let nested = project.join("src");
            let outside = base.join("outside");
            fs::create_dir_all(&nested)?;
            fs::create_dir(&outside)?;
            fs::write(
                nested.join("main.txt"),
                "header\r\nneedle café\r\nNeedle\r\n",
            )?;
            fs::write(project.join(".env"), "needle protected fixture")?;
            fs::write(outside.join("sentinel.txt"), "needle outside fixture")?;
            fs::hard_link(outside.join("sentinel.txt"), nested.join("alias.txt"))?;
            fs::write(nested.join("binary.txt"), b"needle \0\xff")?;
            junction(&project, "portal", outside.to_str().unwrap())?;
            let settings = ToolsSettings::default();
            let registered =
                [nxa_tools::windows_workspace_search_tool(&project, &settings).unwrap()];
            assert_eq!(registered[0].access(), ToolAccess::Read);
            let search = |path: &str, query: &str, context: &ToolContext| {
                execute(
                    &registered,
                    "host_search",
                    serde_json::json!({ "path":path, "query":query }),
                    context,
                )
            };
            let result = search(".", "needle", &context(1024));
            assert_eq!(result.status(), ExecutionStatus::Succeeded);
            assert_eq!(result.content(), "src/main.txt:2:needle café\n");
            assert!(!result.is_truncated());
            assert_eq!(
                search("src", "needle", &context(1024)).content(),
                "main.txt:2:needle café\n"
            );
            assert_denied(search("portal", "needle", &context(1024)));
            assert_denied(search("../outside", "needle", &context(1024)));
            assert_ne!(
                search(".", "", &context(1024)).status(),
                ExecutionStatus::Succeeded
            );
            let token = CancellationToken::new();
            token.cancel();
            assert_eq!(
                search(
                    ".",
                    "needle",
                    &context(1024).with_control(token, Instant::now() + Duration::from_secs(1))
                )
                .status(),
                ExecutionStatus::Cancelled
            );
            let settings = ToolsSettings {
                list_entry_limit: 1,
                ..settings
            };
            let limited = [nxa_tools::windows_workspace_search_tool(&project, &settings).unwrap()];
            let result = execute(
                &limited,
                "host_search",
                serde_json::json!({"path":".","query":"needle"}),
                &context(1024),
            );
            assert_eq!(result.status(), ExecutionStatus::Succeeded);
            assert_eq!(result.content(), "src/main.txt:2:needle café\n");
            assert!(!result.is_truncated());
            fs::remove_dir(project.join("portal"))?;
            Ok(())
        },
    )
}

#[cfg(feature = "windows-exec-beta")]
#[test]
fn workspace_search_budgets_stop_with_shared_markers() -> io::Result<()> {
    fixture(
        "workspace_search_budgets_stop_with_shared_markers",
        |base| {
            let project = base.join("project");
            fs::create_dir(&project)?;
            let file = b"needle\n";
            for name in ["a.txt", "b.txt", "c.txt"] {
                fs::write(project.join(name), file)?;
            }
            let settings = ToolsSettings::default();
            let search = |scan_entries: usize, total_read_bytes: u64, context: &ToolContext| {
                let registered = [nxa_tools::windows_workspace_search_tool_with_budgets(
                    &project,
                    &settings,
                    scan_entries,
                    total_read_bytes,
                )
                .unwrap()];
                execute(
                    &registered,
                    "host_search",
                    serde_json::json!({"path":".","query":"needle"}),
                    context,
                )
            };

            let scan = search(2, u64::MAX, &context(1024));
            assert_eq!(scan.status(), ExecutionStatus::Succeeded);
            assert!(scan.is_truncated());
            assert_eq!(
                scan.content()
                    .lines()
                    .filter(|line| line.ends_with(":needle"))
                    .count(),
                2
            );
            assert!(
                scan.content()
                    .ends_with("[search stopped: scan budget reached]\n")
            );

            let read = search(usize::MAX, file.len() as u64 + 3, &context(1024));
            assert_eq!(read.status(), ExecutionStatus::Succeeded);
            assert!(read.is_truncated());
            assert_eq!(
                read.content()
                    .lines()
                    .filter(|line| line.ends_with(":needle"))
                    .count(),
                1
            );
            assert!(
                read.content()
                    .ends_with("[search stopped: read budget reached]\n")
            );
            Ok(())
        },
    )
}

#[test]
fn list_entry_limit_above_the_previous_scan_cap_is_accepted() -> io::Result<()> {
    fixture(
        "list_entry_limit_above_the_previous_scan_cap_is_accepted",
        |base| {
            let project = base.join("project");
            fs::create_dir(&project)?;
            fs::write(project.join("note.txt"), b"visible")?;
            let settings = ToolsSettings {
                list_entry_limit: 4_097,
                ..ToolsSettings::default()
            };
            let registered = nxa_tools::project_read_tools(&project, &settings).unwrap();
            let listing = call(&registered, "host_list", ".");
            assert_eq!(
                listing.status(),
                ExecutionStatus::Succeeded,
                "{}",
                listing.content()
            );
            assert_eq!(listing.content(), "note.txt\n");
            Ok(())
        },
    )
}

#[cfg(feature = "windows-exec-beta")]
#[test]
fn runtime_host_write_is_automatic_but_respects_read_only_and_no_clobber() -> io::Result<()> {
    use std::sync::Arc;

    use nxa_core::{
        CommandReply, EventPayload, Limits, RequestId, RunOutcome, SessionId, SubmitCommand,
    };
    use nxa_fakes::{FakeProvider, candidate, stop_turn, tool_turn};
    use nxa_runtime::{Policy, Runtime, RuntimeConfig};

    fixture(
        "runtime_host_write_is_automatic_but_respects_read_only_and_no_clobber",
        |base| {
            let project = base.join("project");
            fs::create_dir(&project)?;
            let target = project.join("result.txt");
            let wait = Duration::from_secs(15);
            tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()?
                .block_on(async {
                    for (read_only, text, expected, effect) in [
                        (
                            true,
                            "denied",
                            ExecutionStatus::Denied,
                            EffectState::NotStarted,
                        ),
                        (
                            false,
                            "first",
                            ExecutionStatus::Succeeded,
                            EffectState::KnownApplied,
                        ),
                        (
                            false,
                            "never overwrite",
                            ExecutionStatus::Denied,
                            EffectState::NotStarted,
                        ),
                    ] {
                        let args =
                            serde_json::json!({"path":"result.txt","content":text}).to_string();
                        let provider = Arc::new(FakeProvider::new(vec![
                            tool_turn(vec![candidate(
                                "item",
                                "provider-call",
                                "host_write",
                                &args,
                            )]),
                            stop_turn("fixture complete"),
                        ]));
                        let policy = Policy::windows_beta();
                        let config = RuntimeConfig {
                            limits: Limits::m0_test(),
                            policy,
                            has_approval_handler: true,
                        };
                        let (runtime, mut events) = Runtime::try_new(
                            config,
                            provider,
                            vec![nxa_tools::windows_workspace_create_tool(&project).unwrap()],
                        )
                        .unwrap();
                        let submit = runtime
                            .submit(
                                SubmitCommand::new(
                                    RequestId::new("submit").unwrap(),
                                    SessionId::new("file-fixture").unwrap(),
                                    "Synthetic file creation.",
                                    "m0-test",
                                )
                                .unwrap()
                                .with_read_only(read_only),
                            )
                            .await;
                        assert_eq!(submit.reply(), CommandReply::Accepted);
                        let run = submit.run().unwrap().clone();
                        let outcome = tokio::time::timeout(wait, async {
                            let mut outcome = None;
                            loop {
                                let event = events.control.recv().await.unwrap();
                                assert_eq!(event.run(), &run);
                                match event.payload() {
                                    EventPayload::ApprovalRequired(_) => {
                                        panic!("native project creation must not ask for approval");
                                    }
                                    EventPayload::ToolStarted(_) if read_only => {
                                        panic!("read-only file creation dispatched");
                                    }
                                    EventPayload::ToolFinished(info) => {
                                        assert!(outcome.replace(info.outcome.clone()).is_none());
                                    }
                                    EventPayload::RunFinished(finished) => {
                                        assert_eq!(finished.outcome(), RunOutcome::Completed);
                                        break outcome.expect("file tool did not finish");
                                    }
                                    _ => {}
                                }
                            }
                        })
                        .await
                        .expect("completion deadline");
                        assert_eq!(outcome.status(), expected, "{outcome:?}");
                        assert_eq!(outcome.effect(), effect);
                        if read_only {
                            assert!(!target.exists());
                        } else {
                            assert_eq!(fs::read(&target)?, b"first");
                        }
                    }
                    assert_eq!(fs::read_dir(&project)?.count(), 1);
                    Ok(())
                })
        },
    )
}

fn junction(project: &Path, leaf: &str, target: &str) -> io::Result<()> {
    let windows = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("SystemRoot unavailable"))?;
    let status = Command::new(windows.join(r"System32\cmd.exe"))
        .args(["/d", "/c", "mklink", "/j", leaf, target])
        .current_dir(project)
        .status()?;
    assert!(status.success(), "junction fixture setup failed");
    Ok(())
}

fn distinct_short_leaf(path: &Path) -> io::Result<Option<OsString>> {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = [0u16; 1024];
    // SAFETY: a terminated fixture path and bounded output buffer.
    let used = unsafe { GetShortPathNameW(wide.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) }
        as usize;
    if used == 0 {
        return Err(io::Error::last_os_error());
    }
    let short = PathBuf::from(OsString::from_wide(
        buffer
            .get(..used)
            .filter(|_| used < buffer.len())
            .ok_or_else(|| io::Error::other("short path did not fit"))?,
    ));
    let leaf = short
        .file_name()
        .ok_or_else(|| io::Error::other("missing short name"))?;
    let original = path.file_name().unwrap_or(OsStr::new(""));
    Ok((!leaf.eq_ignore_ascii_case(original)).then(|| leaf.to_owned()))
}
