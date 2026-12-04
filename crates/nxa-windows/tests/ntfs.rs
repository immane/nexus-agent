#![cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]

#[path = "ntfs/listing.rs"]
mod listing;
#[path = "ntfs/replace.rs"]
mod replace;

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use nxa_windows::ntfs::BoundRoot;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn create() -> io::Result<Self> {
        for _ in 0..32 {
            let path = std::env::temp_dir().join(format!(
                "nxa-ntfs-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("NTFS fixture cleanup failed: {error}");
        }
    }
}

#[test]
fn bound_read_and_change_stamp_on_existing_unicode_path() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let project = fixture.0.join("作業 space");
    fs::create_dir_all(project.join("nested"))?;
    let path = project.join(r"nested\source.txt");
    fs::write(&path, b"initial")?;

    let root = BoundRoot::open(&project)?;
    let mut file = root.open_file(Path::new(r"nested\source.txt"))?;
    let expected = file.stamp()?.validate_replaceable()?;
    assert_ne!(root.identity(), expected.identity());
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    assert_eq!(text, "initial");

    fs::write(&path, b"a different length")?;
    let changed = file.stamp()?.validate_replaceable()?;
    assert_eq!(expected.identity(), changed.identity());
    assert_ne!(expected, changed);

    fs::rename(&path, project.join(r"nested\previous.txt"))?;
    fs::write(&path, b"new object")?;
    let current = root.open_file(Path::new(r"nested\source.txt"))?.stamp()?;
    assert_ne!(current.identity(), changed.identity());
    assert_eq!(file.stamp()?.identity(), changed.identity());
    Ok(())
}

#[test]
fn aliases_share_identity_but_are_not_replacement_sources() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let project = fixture.0.join("project");
    fs::create_dir(&project)?;
    let original = project.join("file.txt");
    fs::write(&original, b"sentinel")?;
    let root = BoundRoot::open(&project)?;
    let file = root.open_file(Path::new("file.txt"))?;
    let before = file.stamp()?.validate_replaceable()?;

    let outside = fixture.0.join("outside-link.txt");
    fs::hard_link(&original, &outside)?;
    fs::hard_link(&original, project.join("alias.txt"))?;
    for name in ["file.txt", "alias.txt"] {
        let stamp = root.open_file(Path::new(name))?.stamp()?;
        assert_eq!(stamp.identity(), before.identity());
        assert_eq!(
            stamp.validate_replaceable().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
    assert_ne!(file.stamp()?, before);
    assert_eq!(fs::read(outside)?, b"sentinel");
    Ok(())
}

#[test]
fn readonly_ntfs_entry_is_not_a_replacement_source() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let path = fixture.0.join("readonly.txt");
    fs::write(&path, b"readable")?;
    let original = fs::metadata(&path)?.permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly)?;
    let result = (|| {
        BoundRoot::open(&fixture.0)?
            .open_file(Path::new("readonly.txt"))?
            .stamp()
    })();
    fs::set_permissions(&path, original)?;
    assert_eq!(
        result?.validate_replaceable().unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    assert_eq!(fs::read(&path)?, b"readable");
    Ok(())
}

#[test]
fn file_handle_keeps_ancestor_bindings_live() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let ancestor = fixture.0.join("ancestor");
    let project = ancestor.join("project");
    let nested = project.join("nested");
    fs::create_dir_all(&nested)?;
    fs::write(nested.join("file.txt"), b"held")?;
    let root = BoundRoot::open(&project)?;
    let mut file = root.open_file(Path::new(r"nested\file.txt"))?;
    drop(root);

    let moved_parent = fixture.0.join("moved");
    let moved_nested = project.join("other");
    assert!(fs::rename(&ancestor, &moved_parent).is_err());
    assert!(fs::rename(&nested, &moved_nested).is_err());
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    assert_eq!(bytes, b"held");
    drop(file);

    fs::rename(&nested, &moved_nested)?;
    fs::rename(&ancestor, &moved_parent)?;
    Ok(())
}

#[test]
fn refuses_junctions_in_root_and_in_relative_walk() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let project = fixture.0.join("project");
    let outside = fixture.0.join("outside");
    fs::create_dir(&project)?;
    fs::create_dir_all(outside.join("nested"))?;
    fs::write(outside.join(r"nested\sentinel.txt"), b"outside checkout")?;
    make_junction(&project)?;
    let junction = project.join("junction");

    let target = r"nested\sentinel.txt";
    assert_eq!(fs::read(junction.join(target))?, b"outside checkout");
    let root = BoundRoot::open(&project)?;
    assert!(BoundRoot::open(&junction.join("nested")).is_err());
    assert!(
        root.open_file(Path::new(r"junction\nested\sentinel.txt"))
            .is_err()
    );
    assert!(root.open_file(Path::new("junction")).is_err());
    assert!(
        root.open_file(Path::new(r"..\outside\nested\sentinel.txt"))
            .is_err()
    );
    assert!(root.open_file(Path::new("file.txt:$DATA")).is_err());
    let redirected = Path::new(r"junction\nested\new.txt");
    assert!(root.create_new(redirected, b"write", || Ok(())).is_err());
    assert!(!outside.join(r"nested\new.txt").try_exists()?);
    fs::remove_dir(&junction)?;
    Ok(())
}

fn make_junction(project: &Path) -> io::Result<()> {
    let system = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("test requires an absolute SystemRoot"))?;
    let status = Command::new(system.join(r"System32\cmd.exe"))
        .args(["/d", "/c", "mklink", "/j", "junction", r"..\outside"])
        .current_dir(project)
        .status()?;
    assert!(status.success(), "fixture junction creation failed");
    Ok(())
}

#[test]
fn staged_create_publishes_complete_content_and_file_identity() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let directory = fixture.0.join("branch");
    fs::create_dir(&directory)?;
    let root = BoundRoot::open(&fixture.0)?;
    let path = Path::new(r"branch\新 file.txt");
    let absolute = fixture.0.join(path);
    let contents = vec![42; 128 * 1024];
    let id = root.create_new(path, &contents, || {
        assert!(!absolute.try_exists()?);
        assert_eq!(
            fs::read_dir(&directory)?.count(),
            1,
            "expected only staging"
        );
        Ok(())
    })?;
    assert_eq!(root.open_file(path)?.stamp()?.identity(), id);
    assert_eq!(fs::read(absolute)?, contents);
    assert_eq!(fs::read_dir(directory)?.count(), 1, "staging entry leaked");
    Ok(())
}

#[test]
fn staged_create_preserves_existing_entries_and_outside_hard_link() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let project = fixture.0.join("project");
    fs::create_dir(&project)?;
    let outside = fixture.0.join("outside.txt");
    fs::write(&outside, b"outside sentinel")?;
    fs::hard_link(&outside, project.join("tracked.txt"))?;
    let root = BoundRoot::open(&project)?;
    let source = Path::new("tracked.txt");
    let original = root.open_file(source)?.stamp()?.identity();
    for path in [source, Path::new("TRACKED.TXT")] {
        let error = root
            .create_new(path, b"must not replace", || Ok(()))
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    }
    assert_eq!(root.open_file(source)?.stamp()?.identity(), original);
    assert_eq!(fs::read(project.join(source))?, b"outside sentinel");
    assert_eq!(fs::read(&outside)?, b"outside sentinel");
    assert_eq!(fs::read_dir(project)?.count(), 1, "staging entry leaked");
    Ok(())
}

#[test]
fn staged_create_refuses_a_target_created_at_commit() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let root = BoundRoot::open(&fixture.0)?;
    fs::create_dir(fixture.0.join("Notes"))?;
    let name = Path::new("notes/new.txt");
    let path = fixture.0.join(name);
    let mut checks = 0;
    let error = root
        .create_new_checked(name, b"losing writer", |actual, _| {
            assert_eq!(actual, Path::new(r"Notes\new.txt"));
            checks += 1;
            if checks == 2 {
                fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)?
                    .write_all(b"winning writer")?;
            }
            Ok(())
        })
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    assert_eq!(checks, 2);
    assert_eq!(fs::read(path)?, b"winning writer");
    assert_eq!(fs::read_dir(fixture.0.join("Notes"))?.count(), 1);
    Ok(())
}

#[test]
fn staged_create_denial_cleans_up_without_publishing() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let root = BoundRoot::open(&fixture.0)?;
    for kind in [io::ErrorKind::Interrupted, io::ErrorKind::PermissionDenied] {
        let name = Path::new("denied.txt");
        let error = root
            .create_new(name, b"uncommitted", || Err(kind.into()))
            .unwrap_err();
        assert_eq!(error.kind(), kind, "{error}");
        assert!(!fixture.0.join(name).try_exists()?);
        assert_eq!(fs::read_dir(&fixture.0)?.count(), 0);
    }
    for name in [r"absent\file", r"..\file", "file:stream", "n012abcd.nxa"] {
        let result = root.create_new(Path::new(name), b"invalid", || {
            panic!("invalid target reached commit")
        });
        assert!(result.is_err(), "{name}");
    }
    assert_eq!(fs::read_dir(&fixture.0)?.count(), 0);
    Ok(())
}
