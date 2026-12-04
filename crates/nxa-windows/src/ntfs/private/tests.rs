use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::*;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> io::Result<Self> {
        for _ in 0..32 {
            let path = std::env::temp_dir().join(format!(
                "nxa-private-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("private NTFS fixture cleanup failed: {error}");
        }
    }
}

fn permissive() -> io::Result<SecurityDescriptor> {
    let sid = current_user_sid_text()?;
    // Give Everyone read access only to these disposable synthetic fixtures.
    SecurityDescriptor::from_sddl(&format!("O:{sid}D:P(A;OICI;FA;;;{sid})(A;OICI;FR;;;WD)"))
}

fn assert_denied<T>(result: io::Result<T>) {
    let error = result.err().expect("expected private storage refusal");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{error}");
}

#[test]
fn creation_descriptor_reports_an_explicit_owner() -> io::Result<()> {
    let descriptor = SecurityDescriptor::current_user()?;
    descriptor.explicit_owner()?;
    let no_owner = SecurityDescriptor::from_sddl("D:P(A;;FA;;;SY)")?;
    assert_denied(no_owner.explicit_owner());
    Ok(())
}

#[test]
fn owner_ace_requires_exact_type_flags_size_access_and_sid() {
    let owner = [1, 0, 0, 0, 0, 0, 0, 5];
    let mut ace = vec![ACCESS_ALLOWED_ACE_TYPE as u8, 0, 16, 0];
    ace.extend_from_slice(&FILE_ALL_ACCESS.to_le_bytes());
    ace.extend_from_slice(&owner);
    assert!(is_private_owner_ace(&ace, &owner));
    for index in [0, 1, 2, 4, 8] {
        let mut different = ace.clone();
        different[index] ^= 1;
        assert!(!is_private_owner_ace(&different, &owner));
    }
    assert!(!is_private_owner_ace(&ace[..7], &owner));
    assert!(!is_private_owner_ace(&ace[..15], &owner));
}

#[test]
fn private_creation_does_not_inherit_broad_parent_rules() -> io::Result<()> {
    let temp = Fixture::new()?;
    let base = BoundRoot::open(&temp.0)?;
    let permissive = permissive()?;
    let parent = open_at_with_security(
        base.parent(&[]),
        &component(OsStr::new("broad"))?,
        FILE_TRAVERSE | READ_CONTROL,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        FILE_CREATE,
        FILE_DIRECTORY_FILE,
        Some(&permissive),
    )?;
    let expected = SecurityDescriptor::current_user()?;
    assert_denied(verify_descriptor(&parent, &expected));
    let directory = temp.0.join("broad");
    let name = OsStr::new("私有 data");
    let leaf = OsStr::new("synthetic.json");
    let private = PrivateDirectory::open_or_create(&directory, name)?;
    assert_eq!(private.read(leaf, 16)?, None);
    private.try_writer()?.create_new(leaf, b"fixture")?;
    drop(private);

    let private = PrivateDirectory::open_or_create(&directory, name)?;
    assert_eq!(
        private.read(leaf, 16)?.as_deref(),
        Some(b"fixture".as_slice())
    );
    assert_eq!(
        private.read(leaf, 6).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    Ok(())
}

#[test]
fn refuses_existing_broad_directory_and_file_without_repair() -> io::Result<()> {
    let temp = Fixture::new()?;
    let base = BoundRoot::open(&temp.0)?;
    let name = OsStr::new("broad");
    let permissive = permissive()?;
    let dir = open_at_with_security(
        base.parent(&[]),
        &component(name)?,
        FILE_TRAVERSE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        FILE_CREATE,
        FILE_DIRECTORY_FILE,
        Some(&permissive),
    )?;
    assert_denied(PrivateDirectory::open_or_create(&temp.0, name));
    assert_denied(PrivateDirectory::open_or_create(&temp.0, name));
    drop(dir);

    let dir = PrivateDirectory::open_or_create(&temp.0, OsStr::new("private"))?;
    let name = OsStr::new("broad.json");
    let mut file = open_at_with_security(
        &dir.directory,
        &component(name)?,
        FILE_WRITE_DATA,
        FILE_SHARE_READ,
        FILE_CREATE,
        FILE_NON_DIRECTORY_FILE,
        Some(&permissive),
    )?;
    file.write_all(b"synthetic existing file")?;
    drop(file);
    assert_denied(dir.read(name, 128));
    assert_denied(dir.read(name, 128));
    assert_eq!(
        fs::read(temp.0.join("private").join(name))?,
        b"synthetic existing file"
    );
    Ok(())
}

#[test]
fn collision_keeps_original_and_cleans_the_private_stage() -> io::Result<()> {
    let temp = Fixture::new()?;
    let path = temp.0.join("private");
    let first = PrivateDirectory::open_or_create(&temp.0, OsStr::new("private"))?;
    eprintln!("private collision: initial directory bound");
    let other = PrivateDirectory::open_or_create(&temp.0, OsStr::new("Private"))?;
    eprintln!("private collision: case alias rebound");
    first
        .try_writer()?
        .create_new(OsStr::new("state.json"), b"original bytes")?;
    eprintln!("private collision: first file published");
    let error = other
        .try_writer()?
        .create_new(OsStr::new("STATE.JSON"), b"refused bytes")
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    eprintln!("private collision: conflicting publication refused");
    assert_eq!(
        first.read(OsStr::new("state.json"), 32)?.unwrap(),
        b"original bytes"
    );
    let mut names: Vec<_> = fs::read_dir(path)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<io::Result<_>>()?;
    names.sort_unstable();
    assert_eq!(names, [OsStr::new(WRITER_LOCK), OsStr::new("state.json")]);
    Ok(())
}

#[test]
fn rejects_hard_links_reserved_names_and_junctions() -> io::Result<()> {
    let temp = Fixture::new()?;
    let dir = PrivateDirectory::open_or_create(&temp.0, OsStr::new("private"))?;
    let original = OsStr::new("orig.json");
    let mut writer = dir.try_writer()?;
    writer.create_new(original, b"synthetic bytes")?;
    let private = temp.0.join("private");
    fs::hard_link(private.join(original), private.join("alias.json"))?;
    assert_denied(dir.read(original, 64));
    assert_denied(dir.read(OsStr::new("alias.json"), 64));
    assert!(
        writer
            .create_new(OsStr::new(r"..\out.json"), b"refused")
            .is_err()
    );
    assert!(dir.read(OsStr::new("N0000001.NXA"), 64).is_err());

    let system = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("SystemRoot unavailable"))?;
    let result = Command::new(system.join(r"System32\cmd.exe"))
        .args(["/d", "/c", "mklink", "/j", "junction", "private"])
        .current_dir(&temp.0)
        .output()?;
    assert!(result.status.success(), "junction fixture creation failed");
    assert_denied(PrivateDirectory::open_or_create(
        &temp.0,
        OsStr::new("junction"),
    ));
    assert!(
        PrivateDirectory::open_or_create(&temp.0.join("junction"), OsStr::new("nested")).is_err()
    );
    fs::remove_dir(temp.0.join("junction"))?;
    Ok(())
}

#[test]
fn writer_is_exclusive_until_dropped_and_keeps_one_lock_object() -> io::Result<()> {
    let temp = Fixture::new()?;
    let dir = PrivateDirectory::open_or_create(&temp.0, OsStr::new("private"))?;
    let alias = PrivateDirectory::open_or_create(&temp.0, OsStr::new("Private"))?;
    let mut writer = dir.try_writer()?;
    let lock_id = file_stamp(&writer._lock)?.identity();
    assert_busy(alias.try_writer());
    let separate = PrivateDirectory::open_or_create(&temp.0, OsStr::new("separate"))?;
    let _separate_writer = separate.try_writer()?;
    assert_eq!(
        dir.read(OsStr::new("nxa.lck"), 16).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(
        writer
            .create_new(OsStr::new("nxa.lck"), b"not payload")
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidInput
    );
    writer.create_new(OsStr::new("state.json"), b"synthetic")?;
    assert_eq!(
        alias.read(OsStr::new("state.json"), 16)?.as_deref(),
        Some(b"synthetic".as_slice())
    );
    drop(writer);
    let next = alias.try_writer()?;
    assert_eq!(file_stamp(&next._lock)?.identity(), lock_id);
    Ok(())
}

#[test]
fn writer_refuses_open_or_modified_lock_objects() -> io::Result<()> {
    let temp = Fixture::new()?;
    let path = temp.0.join("private").join(WRITER_LOCK);
    let dir = PrivateDirectory::open_or_create(&temp.0, OsStr::new("private"))?;
    let broad = open_at_with_security(
        &dir.directory,
        &component(OsStr::new(WRITER_LOCK))?,
        FILE_READ_DATA,
        FILE_SHARE_READ,
        FILE_CREATE,
        FILE_NON_DIRECTORY_FILE,
        Some(&permissive()?),
    )?;
    // Even an open reader that is not using this lock API blocks an
    // exclusive data open. Once closed, the broad ACL is itself refused.
    assert_busy(dir.try_writer());
    drop(broad);
    assert_denied(dir.try_writer());
    assert_eq!(fs::metadata(&path)?.len(), 0);
    fs::remove_file(&path)?;

    drop(dir.try_writer()?);
    let alias = path.with_file_name("alias.lck");
    fs::hard_link(&path, &alias)?;
    assert_denied(dir.try_writer());
    fs::remove_file(alias)?;
    fs::write(&path, b"synthetic nonempty lock")?;
    assert_denied(dir.try_writer());
    assert_eq!(fs::read(path)?, b"synthetic nonempty lock");
    Ok(())
}

const CHILD_FIXTURE: &str = "NXA_TEST_PRIVATE_WRITER_CHILD";
const CHILD_READY: &str = "private writer child acquired lock";

#[test]
fn writer_is_released_when_the_holding_process_is_terminated() -> io::Result<()> {
    if let Some(path) = std::env::var_os(CHILD_FIXTURE) {
        let path = PathBuf::from(path);
        if path.parent() != Some(std::env::temp_dir().as_path())
            || !path
                .file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.starts_with("nxa-private-"))
        {
            return Err(io::Error::other("invalid private writer fixture path"));
        }
        let dir = PrivateDirectory::open_or_create(&path, OsStr::new("private"))?;
        let _writer = dir.try_writer()?;
        println!("{CHILD_READY}");
        io::stdout().flush()?;
        // Hold the handle until termination or until the parent closes the
        // pipe on error/exit. No files or machine settings are modified here.
        io::stdin().read_exact(&mut [0])?;
        return Ok(());
    }

    let temp = Fixture::new()?;
    let mut child = WriterChild(
        Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "ntfs::private::tests::writer_is_released_when_the_holding_process_is_terminated",
                "--nocapture",
            ])
            .env(CHILD_FIXTURE, &temp.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let stdout = child.0.stdout.take().expect("child stdout is piped");
    let (send, ready) = mpsc::sync_channel(1);
    let log = std::thread::spawn(move || -> io::Result<()> {
        for line in BufReader::new(stdout).lines() {
            let line = line?;
            if line.ends_with(CHILD_READY) {
                let _ = send.try_send(());
            }
        }
        Ok(())
    });
    ready
        .recv_timeout(Duration::from_secs(15))
        .map_err(|_| io::Error::other("private writer child never became ready"))?;

    let dir = PrivateDirectory::open_or_create(&temp.0, OsStr::new("Private"))?;
    assert_busy(dir.try_writer());
    assert!(child.0.try_wait()?.is_none(), "writer child exited early");
    eprintln!("private writer: competing process refused");
    child.0.kill()?;
    assert!(!child.0.wait()?.success());
    log.join().expect("writer child log thread")?;

    let mut writer = dir.try_writer()?;
    writer.create_new(OsStr::new("after.json"), b"synthetic bytes")?;
    assert_eq!(
        dir.read(OsStr::new("after.json"), 32)?.as_deref(),
        Some(b"synthetic bytes".as_slice())
    );
    eprintln!("private writer: reacquired after termination");
    Ok(())
}

struct WriterChild(Child);

impl Drop for WriterChild {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn assert_busy(result: io::Result<PrivateWriter<'_>>) {
    let error = result.err().expect("expected a competing writer refusal");
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock, "{error}");
}

#[test]
fn existing_append_checks_bytes_and_keeps_file_identity() -> io::Result<()> {
    let temp = Fixture::new()?;
    let dir = PrivateDirectory::open_or_create(&temp.0, OsStr::new("private"))?;
    let log = OsStr::new("journal.jsonl");
    let mut writer = dir.try_writer()?;
    assert_eq!(
        writer
            .append_existing(log, b"", b"first\n", 64)
            .unwrap_err()
            .kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(dir.read(log, 64)?, None);
    writer.create_new(log, b"first\n")?;
    let path = temp.0.join("private");
    let root = BoundRoot::open(&path)?;
    let before = root
        .inspect_entry(Path::new(log))?
        .expect("original journal")
        .0;
    for expected in [b"stale\n".as_slice(), b""] {
        assert_eq!(
            writer
                .append_existing(log, expected, b"second\n", 64)
                .unwrap_err()
                .kind(),
            io::ErrorKind::WouldBlock,
        );
    }
    assert_eq!(
        writer
            .append_existing(log, b"first\n", b"second\n", 8)
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData,
    );
    assert_eq!(dir.read(log, 64)?.as_deref(), Some(b"first\n".as_slice()));
    writer.append_existing(log, b"first\n", b"second\n", 64)?;
    assert_eq!(
        dir.read(log, 64)?.as_deref(),
        Some(b"first\nsecond\n".as_slice())
    );
    assert_eq!(
        root.inspect_entry(Path::new(log))?
            .expect("appended journal")
            .0,
        before
    );
    Ok(())
}

#[test]
fn append_refuses_shared_open_and_hard_link_without_modification() -> io::Result<()> {
    let temp = Fixture::new()?;
    let dir = PrivateDirectory::open_or_create(&temp.0, OsStr::new("private"))?;
    let log = OsStr::new("journal.jsonl");
    let mut writer = dir.try_writer()?;
    writer.create_new(log, b"original")?;
    let path = temp.0.join("private");
    let root = BoundRoot::open(&path)?;
    let reader = root.open_file(Path::new(log))?;
    let error = writer
        .append_existing(log, b"original", b"append", 64)
        .unwrap_err();
    assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
    drop(reader);

    let alias = path.join("alias.jsonl");
    fs::hard_link(path.join(log), &alias)?;
    assert_denied(writer.append_existing(log, b"original", b"append", 64));
    assert_eq!(fs::read(alias)?, b"original");
    Ok(())
}
