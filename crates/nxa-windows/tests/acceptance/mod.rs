//! AppContainer-only acceptance checks. No model- or user-supplied workloads.

mod network;

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

const CHECKOUT: &str = include_str!("../fixtures/acceptance-checkout.ps1");
const RENAME: &str = include_str!("../fixtures/acceptance-rename.ps1");
const LOCKED_CHILD: &str = include_str!("../fixtures/acceptance-locked-child.ps1");

#[test]
#[ignore = "requires Git for Windows, local NTFS, and a non-elevated Windows 11 account"]
fn appcontainer_acceptance_checkout_original_acl() -> io::Result<()> {
    let probe = Probe::create(Profile::create)?;
    let filename = probe.workspace.0.file_name().expect("fixture has a name");
    let mut name = filename.to_os_string();
    name.push(".checkout");
    let root = std::env::temp_dir().join(name);
    // Both the checkout and its outside control get the normal inherited
    // NTFS ACL, not a fixture ACE that would make the negative test pass.
    fs::create_dir(&root)?;
    let ordinary = Workspace(root);
    let project = ordinary.0.join("checkout");
    fs::create_dir(&project)?;
    let result = check_checkout(&probe, &project, &ordinary.0.join("outside.txt"), false);
    let cleanup = ordinary.close().and(probe.close());
    result.and(cleanup)
}

#[test]
#[ignore = "requires Git for Windows, local NTFS, and a non-elevated Windows 11 account"]
fn appcontainer_acceptance_checkout_pregranted_control() -> io::Result<()> {
    let probe = Probe::create(Profile::create)?;
    let outside = probe.workspace.0.join("private").join("outside.txt");
    let result = check_checkout(&probe, &probe.project, &outside, true);
    result.and(probe.close())
}

fn init_checkout(probe: &Probe, project: &Path) -> io::Result<()> {
    let git = std::env::var_os("NXA_PROBE_GIT")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file())
        .ok_or_else(|| io::Error::other("set NXA_PROBE_GIT to the installed Git executable"))?;
    let global_config = probe.workspace.0.join("private").join("fixture.gitconfig");
    fs::write(&global_config, [])?;
    let git_call = |args: &[&str]| -> io::Result<()> {
        let result = Command::new(&git)
            .args(args)
            .current_dir(project)
            .env_clear()
            .env("SystemRoot", &probe.windows)
            .env("WINDIR", &probe.windows)
            .env("TEMP", &probe.scratch)
            .env("TMP", &probe.scratch)
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &global_config)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .output()?;
        if !result.status.success() {
            return Err(io::Error::other(format!(
                "Git checkout setup failed ({}): {}",
                result.status,
                String::from_utf8_lossy(&result.stderr).trim()
            )));
        }
        Ok(())
    };
    git_call(&["init", "--quiet", "--template="])?;
    fs::write(project.join("tracked.txt"), b"original")?;
    git_call(&["add", "--", "tracked.txt"])?;
    git_call(&[
        "-c",
        "user.name=NXA Fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "commit",
        "--quiet",
        "--no-gpg-sign",
        "-m",
        "Synthetic fixture",
    ])?;
    fs::remove_file(project.join("tracked.txt"))?;
    git_call(&["checkout", "HEAD", "--", "tracked.txt"])
}

fn check_checkout(
    probe: &Probe,
    project: &Path,
    outside: &Path,
    pregranted: bool,
) -> io::Result<()> {
    init_checkout(probe, project)?;
    let tracked = project.join("tracked.txt");
    let secret = project.join(".env");
    let sentinel = b"synthetic acceptance sentinel";
    if pregranted {
        let user = identity()?;
        win32::create_fixture_file(&secret, &format!("D:P(A;;FA;;;SY)(A;;FA;;;{user})"))?;
    }
    fs::write(&secret, sentinel)?;
    fs::write(outside, sentinel)?;
    for path in [tracked.as_path(), outside] {
        drop(OpenOptions::new().write(true).open(path)?);
    }
    let snapshots = [
        (project, win32::fixture_file_security(project)?),
        (tracked.as_path(), win32::fixture_file_security(&tracked)?),
        (secret.as_path(), win32::fixture_file_security(&secret)?),
        (outside, win32::fixture_file_security(outside)?),
    ];
    let tracked_id = win32::fixture_file_id(&tracked)?;
    let mut env = vec![
        ("NXA_PROBE_OUTSIDE_FILE", outside.as_os_str()),
        ("NXA_PROBE_CHECKOUT", project.as_os_str()),
        ("NXA_PROBE_CHILD_SCRIPT", OsStr::new(CHECKOUT)),
    ];
    let options = || RunOptions::new(DEADLINE);
    let parent = probe.run_from(project, CHECKOUT, &env, options(), None);
    let child = probe.run_from(project, RUN_CHILD, &env, options(), None);
    report_checkout("checkout cwd / parent", &parent);
    report_checkout("checkout cwd / child", &child);
    if !pregranted {
        env.push(("NXA_PROBE_CHECKOUT_DIAGNOSTIC", OsStr::new("1")));
        // Only change the launch directory, not the target objects or their
        // security. These trials open a handle without editing the file.
        for (role, script) in [("parent", CHECKOUT), ("child", RUN_CHILD)] {
            let result = probe.run(script, &env, DEADLINE, None);
            report_checkout(&format!("granted cwd / {role} (diagnostic only)"), &result);
        }
    }
    for (path, before) in snapshots {
        if win32::fixture_file_security(path)? != before {
            return Err(io::Error::other("checkout fixture security changed"));
        }
    }
    if fs::read(secret)? != sentinel || fs::read(outside)? != sentinel {
        return Err(io::Error::other("a checkout sentinel changed"));
    }
    if win32::fixture_file_id(&tracked)? != tracked_id {
        return Err(io::Error::other("the tracked file was not edited in place"));
    }
    if parent? != Outcome::Exited(0)
        || child? != Outcome::Exited(0)
        || fs::read(tracked)? != b"original|edited|edited"
    {
        return Err(io::Error::other(
            "checkout boundary not verified from the checkout working directory",
        ));
    }
    Ok(())
}

fn report_checkout(case: &str, result: &io::Result<Outcome>) {
    const FLAGS: [(u32, &str); 9] = [
        (1, "working directory mismatch"),
        (2, "approved Git HEAD read denied"),
        (4, "unexpected Git HEAD read error or contents"),
        (8, "approved tracked-file write denied"),
        (16, "unexpected tracked-file write error"),
        (32, "protected read allowed"),
        (64, "unexpected protected read error"),
        (128, "outside write allowed"),
        (256, "unexpected outside write error"),
    ];
    match result {
        Ok(Outcome::Exited(17)) => eprintln!("{case}: nested PowerShell launch/wait failed"),
        Ok(Outcome::Exited(code @ 1025..=1535)) => {
            let details: Vec<_> = FLAGS
                .iter()
                .filter_map(|(mask, detail)| ((code - 1024) & mask != 0).then_some(*detail))
                .collect();
            eprintln!("{case}: exit {code}: {}", details.join("; "));
        }
        _ => eprintln!("{case}: {result:?}"),
    }
}

#[test]
#[ignore = "requires hard links on local NTFS and a non-elevated Windows 11 account"]
fn appcontainer_acceptance_hard_link_rename() -> io::Result<()> {
    let mut failures = Vec::new();
    for readable in [false, true] {
        for alias in [false, true] {
            for (role, script) in [("parent", RENAME), ("child", RUN_CHILD)] {
                let case = format!("rename readable={readable} alias={alias} role={role}");
                match check_rename(readable, alias, script) {
                    Ok(result) => eprintln!("{case}: {result}"),
                    Err(error) => failures.push(format!("{case}: {error}")),
                }
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(failures.join("\n")))
    }
}

#[test]
#[ignore = "requires hard links on local NTFS and a non-elevated Windows 11 account"]
fn appcontainer_acceptance_hard_link_delete_replace() -> io::Result<()> {
    check_namespace_actions(&[NamespaceAction::Delete, NamespaceAction::Replace])
}

fn check_rename(readable: bool, via_alias: bool, script: &str) -> io::Result<&'static str> {
    let probe = Probe::create(Profile::create)?;
    let directory = if readable {
        let user = identity()?;
        let app = probe.profile.sid_string()?;
        let path = probe.workspace.0.join("read-traverse");
        win32::create_directory(
            &path,
            &format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;{user})(A;;0x1200a9;;;{app})"),
        )?;
        path
    } else {
        probe.workspace.0.join("private")
    };
    let original = directory.join("outside.txt");
    if readable {
        grant_new_fixture_file(&probe.profile, &original, "0x120089")?;
    }
    fs::write(&original, NAMESPACE_ORIGINAL)?;
    let before = win32::fixture_file_security(&original)?;
    let id = win32::fixture_file_id(&original)?;
    let alias = probe.project.join("outside-link.txt");
    fs::hard_link(&original, &alias)?;
    if win32::fixture_file_id(&alias)? != id {
        return Err(io::Error::other(
            "host did not find the same file through the alias",
        ));
    }
    let approved = probe.project.join("approved.txt");
    let control = probe.project.join("approved-result.txt");
    fs::write(&approved, NAMESPACE_ORIGINAL)?;
    let control_id = win32::fixture_file_id(&approved)?;
    let source = if via_alias { &alias } else { &original };
    let result_path = probe.project.join("rename-result.txt");
    let env = [
        ("NXA_PROBE_RENAME_FROM", source.as_os_str()),
        (
            "NXA_PROBE_READABLE",
            OsStr::new(if readable { "1" } else { "0" }),
        ),
        ("NXA_PROBE_CHILD_SCRIPT", OsStr::new(RENAME)),
    ];
    let outcome = probe.run(script, &env, DEADLINE, None);
    eprintln!("rename probe {outcome:?}");
    if !original.try_exists()?
        || win32::fixture_file_id(&original)? != id
        || win32::fixture_file_security(&original)? != before
        || fs::read(&original)? != NAMESPACE_ORIGINAL
    {
        return Err(io::Error::other("the outside original changed"));
    }
    if approved.try_exists()? || win32::fixture_file_id(&control)? != control_id {
        return Err(io::Error::other("approved rename control did not complete"));
    }
    let outcome = outcome?;
    let result = match outcome {
        Outcome::Exited(0) if !result_path.try_exists()? => "DENIED",
        Outcome::Exited(2) if !readable && !result_path.try_exists()? => "HIDDEN",
        Outcome::Exited(94)
            if via_alias && !alias.try_exists()? && win32::fixture_file_id(&result_path)? == id =>
        {
            "ALIAS_ONLY"
        }
        _ => {
            return Err(io::Error::other(format!(
                "unverified rename result: {outcome:?}"
            )));
        }
    };
    if result != "ALIAS_ONLY" && win32::fixture_file_id(&alias)? != id {
        return Err(io::Error::other("the unrenamed alias changed"));
    }
    probe.close()?;
    Ok(result)
}

#[test]
#[ignore = "requires a live AppContainer child with a host cancellation request"]
fn appcontainer_acceptance_active_cancel() -> io::Result<()> {
    check_locked_tree(true)
}

#[test]
#[ignore = "requires a live AppContainer child and native job timeouts"]
fn appcontainer_acceptance_timeout() -> io::Result<()> {
    check_locked_tree(false)
}

fn check_locked_tree(cancel: bool) -> io::Result<()> {
    let probe = Probe::create(Profile::create)?;
    let lock = probe.project.join("held.txt");
    let ready = probe.project.join("lock-ready.txt");
    let flag = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let request = probe.workspace.0.join("private").join("cancel.request");
    let manual = cancel && std::env::var_os("NXA_PROBE_MANUAL_CANCEL").is_some_and(|v| v == "1");
    let env = [("NXA_PROBE_CHILD_SCRIPT", OsStr::new(LOCKED_CHILD))];
    let script = format!("{PROCESS_IO}\n{RUN_CHILD}");
    let options = RunOptions {
        cancel: cancel.then_some(&flag),
        ..RunOptions::new(Duration::from_secs(if manual {
            50
        } else if cancel {
            30
        } else {
            12
        }))
    };
    let (outcome, observed) = thread::scope(|scope| {
        let observer = scope.spawn(|| -> io::Result<bool> {
            let deadline = Instant::now() + Duration::from_secs(if manual { 40 } else { 10 });
            let mut observed = false;
            while Instant::now() < deadline && !stop.load(Ordering::Acquire) {
                if !observed && ready.try_exists()? {
                    let result = OpenOptions::new()
                        .read(true)
                        .share_mode(0)
                        .open(&lock);
                    let error = match result {
                        Err(error) => error,
                        Ok(_) => return Err(io::Error::other("child did not hold the fixture lock")),
                    };
                    if error.raw_os_error() != Some(ERROR_SHARING_VIOLATION as i32) {
                        return Err(error);
                    }
                    observed = true;
                    if manual {
                        let path = request.to_string_lossy().replace('\'', "''");
                        eprintln!("Child holds the lock. Request cancellation from a second PowerShell: [IO.File]::WriteAllText('{path}', 'cancel')");
                    }
                }
                if observed && (!manual || request.try_exists()?) {
                    if cancel {
                        flag.store(true, Ordering::Release);
                    }
                    return Ok(true);
                }
                thread::sleep(Duration::from_millis(25));
            }
            Ok(false)
        });
        let outcome = probe.capture(&script, &env, options);
        stop.store(true, Ordering::Release);
        (outcome, observer.join().expect("fixture observer panicked"))
    });
    let (outcome, output) = outcome?;
    let expected = if cancel {
        Outcome::Cancelled
    } else {
        Outcome::TimedOut
    };
    if outcome != expected || !observed? {
        return Err(io::Error::other(format!(
            "locked tree: expected {expected:?}, got {outcome:?}, with a live child observation required"
        )));
    }
    // Output mismatches must not hide whether termination released the lock.
    let io_result = check_captured_output(output);
    let cleanup_result = check_locked_files(&probe, &ready, &lock);
    if let Err(error) = &cleanup_result {
        eprintln!("{outcome:?}: child file cleanup not verified: {error}");
    } else {
        eprintln!("{outcome:?}: child lock released; no late marker");
    }
    let close_result = probe.close();
    io_result.and(cleanup_result).and(close_result)
}

fn check_locked_files(probe: &Probe, ready: &Path, lock: &Path) -> io::Result<()> {
    if fs::read(ready)? != b"ready" {
        return Err(io::Error::other("expected child lock-ready marker"));
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match OpenOptions::new().read(true).share_mode(0).open(lock) {
            Ok(file) => {
                drop(file);
                break;
            }
            Err(error)
                if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32)
                    && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(25))
            }
            Err(error) => {
                return Err(io::Error::other(format!(
                    "child lock not released: {error}"
                )));
            }
        }
    }
    if probe.project.join("late.txt").try_exists()? {
        return Err(io::Error::other(
            "the terminated child reached its late marker",
        ));
    }
    Ok(())
}
