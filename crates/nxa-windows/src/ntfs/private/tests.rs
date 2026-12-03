use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Storage::FileSystem::FILE_WRITE_DATA;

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
    private.create_new(leaf, b"fixture")?;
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
    use std::io::Write;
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
    first.create_new(OsStr::new("state.json"), b"original bytes")?;
    eprintln!("private collision: first file published");
    let error = other
        .create_new(OsStr::new("STATE.JSON"), b"refused bytes")
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    eprintln!("private collision: conflicting publication refused");
    assert_eq!(
        first.read(OsStr::new("state.json"), 32)?.unwrap(),
        b"original bytes"
    );
    let names: Vec<_> = fs::read_dir(path)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<io::Result<_>>()?;
    assert_eq!(names, [OsStr::new("state.json")]);
    Ok(())
}

#[test]
fn rejects_hard_links_reserved_names_and_junctions() -> io::Result<()> {
    let temp = Fixture::new()?;
    let dir = PrivateDirectory::open_or_create(&temp.0, OsStr::new("private"))?;
    let original = OsStr::new("orig.json");
    dir.create_new(original, b"synthetic bytes")?;
    let private = temp.0.join("private");
    fs::hard_link(private.join(original), private.join("alias.json"))?;
    assert_denied(dir.read(original, 64));
    assert_denied(dir.read(OsStr::new("alias.json"), 64));
    assert!(
        dir.create_new(OsStr::new(r"..\out.json"), b"refused")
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
