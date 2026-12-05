use std::fs::{self, OpenOptions};

use super::*;

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -ExecutorBinding"]
fn rejects_wrong_bytes_and_names() -> io::Result<()> {
    let directory = fixture("executor-refused")?;
    let executor = directory.join(EXECUTOR_NAME);
    fs::write(&executor, b"not an executable")?;
    let refusal = VerifiedExecutor::open(&executor)
        .err()
        .expect("unpinned file admitted");
    assert_eq!(refusal.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(refusal.to_string(), refused().to_string());
    let renamed = directory.join("other.exe");
    fs::rename(executor, &renamed)?;
    assert!(VerifiedExecutor::open(&renamed).is_err());
    eprintln!("MXC executor binding: refused unpinned bytes and wrong image name");
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -ExecutorBinding"]
fn pinned_executor_is_held_against_write_and_rename() -> io::Result<()> {
    let directory = fixture("executor-pinned")?;
    let trusted = std::env::var_os("NXA_MXC_PROBE_EXECUTOR").expect("use native MXC batch");
    let executor = directory.join(EXECUTOR_NAME);
    // Do not copy the installation's ACL or read-only attribute into the
    // sharing-control fixture.
    fs::write(&executor, fs::read(trusted)?)?;
    let alias = directory.join("other.exe");
    fs::hard_link(&executor, &alias)?;
    let refusal = VerifiedExecutor::open(&executor)
        .err()
        .expect("multiply linked image admitted");
    assert_eq!(refusal.to_string(), refused().to_string());
    fs::remove_file(&alias)?;
    let held = VerifiedExecutor::open(&executor)?;
    assert!(
        held.path
            .file_name()
            .is_some_and(|name| is_executor_name(Path::new(name)))
    );
    assert!(OpenOptions::new().write(true).open(&executor).is_err());
    assert!(fs::rename(&executor, &alias).is_err());
    drop(held);
    drop(OpenOptions::new().write(true).open(&executor)?);
    fs::rename(&executor, &alias)?;
    eprintln!("MXC executor binding: pinned image held; write and rename refused until release");
    Ok(())
}

fn fixture(name: &str) -> io::Result<PathBuf> {
    let root = std::env::var_os("NXA_MXC_PROBE_ROOT").expect("use native MXC batch");
    let dir = PathBuf::from(root).join(name);
    fs::create_dir(&dir)?;
    Ok(dir)
}
