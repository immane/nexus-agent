use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use nxa_windows::ntfs::BoundRoot;
use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

use super::{Fixture, make_junction};

#[test]
fn lists_actual_spelling_and_entry_kind_in_bound_root() -> io::Result<()> {
    let fixture = Fixture::create()?;
    fs::create_dir(fixture.0.join("Mixed Folder"))?;
    fs::write(fixture.0.join("文.txt"), b"root")?;
    let root = BoundRoot::open(&fixture.0)?;
    let host_entries = fs::read_dir(&fixture.0)?.collect::<io::Result<Vec<_>>>()?;
    assert_eq!(host_entries.len(), 2);
    eprintln!("root listing: host positive control passed");

    let listing = root.list_directory(Path::new(""), 2)?;
    assert!(!listing.truncated);
    assert_eq!(listing.entries.len(), 2);
    assert!(
        listing
            .entries
            .iter()
            .any(|entry| entry.name == "Mixed Folder" && entry.is_dir)
    );
    assert!(
        listing
            .entries
            .iter()
            .any(|entry| entry.name == "文.txt" && !entry.is_dir)
    );
    Ok(())
}

#[test]
fn lists_actual_spelling_in_a_nested_bound_directory() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let directory = fixture.0.join(r"Parent\Mixed Folder");
    fs::create_dir_all(&directory)?;
    fs::write(directory.join("Entry.TXT"), b"nested")?;
    let root = BoundRoot::open(&fixture.0)?;
    let host_entries = fs::read_dir(&directory)?.collect::<io::Result<Vec<_>>>()?;
    assert_eq!(host_entries.len(), 1);
    eprintln!("nested listing: host positive control passed");
    let listing = root.list_directory(Path::new(r"parent\mixed folder"), 1)?;
    assert!(!listing.truncated);
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].name, "Entry.TXT");
    assert!(!listing.entries[0].is_dir);
    Ok(())
}

#[test]
fn enumeration_is_bounded_and_restarts_on_each_call() -> io::Result<()> {
    let fixture = Fixture::create()?;
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::write(fixture.0.join(name), [])?;
    }
    fs::create_dir(fixture.0.join("empty"))?;
    let root = BoundRoot::open(&fixture.0)?;
    assert_eq!(
        root.list_directory(Path::new(""), 0).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    let limited = root.list_directory(Path::new(""), 2)?;
    assert!(limited.truncated);
    assert_eq!(limited.entries.len(), 2);
    assert_eq!(root.list_directory(Path::new(""), 2)?, limited);
    let complete = root.list_directory(Path::new(""), 4)?;
    assert!(!complete.truncated);
    assert_eq!(complete.entries.len(), 4);
    for limit in [4_097, usize::MAX] {
        let large = root.list_directory(Path::new(""), limit)?;
        assert!(!large.truncated);
        assert_eq!(large.entries.len(), 4);
    }
    let empty = root.list_directory(Path::new("empty"), 1)?;
    assert!(!empty.truncated);
    assert!(empty.entries.is_empty());
    Ok(())
}

#[test]
fn enumeration_crosses_native_page_boundaries() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let root = BoundRoot::open(&fixture.0)?;
    let stem = "long-".repeat(26);
    let names: Vec<_> = (0..120)
        .map(|index| OsString::from(format!("{stem}{index:03}.txt")))
        .collect();
    for name in &names {
        fs::write(fixture.0.join(name), [])?;
    }
    let limited = root.list_directory(Path::new(""), 90)?;
    assert_eq!(limited.entries.len(), 90);
    assert!(limited.truncated);
    let all = root.list_directory(Path::new(""), names.len())?;
    assert!(!all.truncated);
    let mut actual: Vec<_> = all.entries.into_iter().map(|entry| entry.name).collect();
    actual.sort_unstable();
    assert_eq!(actual, names);
    Ok(())
}

#[test]
fn filtered_entries_consume_budget_but_do_not_expose_reparse_or_staging_names() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let project = fixture.0.join("project");
    let outside = fixture.0.join("outside");
    fs::create_dir(&project)?;
    fs::create_dir(&outside)?;
    fs::write(outside.join("outside.txt"), b"sentinel")?;
    fs::write(project.join("N1234567.NXA"), b"reserved fixture")?;
    make_junction(&project)?;
    fs::write(project.join("ordinary.txt"), [])?;
    let root = BoundRoot::open(&project)?;

    let limited = root.list_directory(Path::new(""), 2)?;
    assert!(
        limited.truncated,
        "filtered entries did not count toward the limit"
    );
    let complete = root.list_directory(Path::new(""), 3)?;
    assert!(!complete.truncated);
    assert_eq!(complete.entries.len(), 1);
    assert_eq!(complete.entries[0].name, "ordinary.txt");
    assert!(root.list_directory(Path::new("junction"), 3).is_err());
    assert!(root.list_directory(Path::new("ordinary.txt"), 3).is_err());
    assert!(root.list_directory(Path::new(r"..\outside"), 3).is_err());
    assert!(
        root.list_directory(Path::new("ordinary.txt:stream"), 3)
            .is_err()
    );
    fs::remove_dir(project.join("junction"))?;
    Ok(())
}

#[test]
fn actual_path_uses_disk_casing_for_every_component() -> io::Result<()> {
    let fixture = Fixture::create()?;
    fs::create_dir(fixture.0.join("Mixed Folder"))?;
    let actual = Path::new(r"Mixed Folder\文 Mixed.TXT");
    fs::write(fixture.0.join(actual), b"data")?;
    let root = BoundRoot::open(&fixture.0)?;
    let file = root.open_file(Path::new("mixed folder/文 mixed.txt"))?;
    assert_eq!(file.actual_path()?.as_os_str(), actual.as_os_str());
    Ok(())
}

#[test]
fn actual_path_distinguishes_hard_link_names_for_one_object() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let root = BoundRoot::open(&fixture.0)?;
    fs::write(fixture.0.join("Original.txt"), b"data")?;
    fs::hard_link(fixture.0.join("Original.txt"), fixture.0.join("Alias.txt"))?;
    let original = root.open_file(Path::new("original.txt"))?;
    let alias = root.open_file(Path::new("alias.txt"))?;
    assert_eq!(alias.stamp()?.identity(), original.stamp()?.identity());
    assert_eq!(original.actual_path()?.as_os_str(), "Original.txt");
    assert_eq!(alias.actual_path()?.as_os_str(), "Alias.txt");
    Ok(())
}

#[test]
fn actual_path_rejects_a_handle_moved_to_a_different_parent() -> io::Result<()> {
    let fixture = Fixture::create()?;
    for name in ["left", "right"] {
        fs::create_dir(fixture.0.join(name))?;
    }
    let name = Path::new(r"left\file.txt");
    let target = fixture.0.join(name);
    fs::write(&target, b"old object")?;
    let root = BoundRoot::open(&fixture.0)?;
    let old = root.open_file(name)?;
    assert_eq!(old.actual_path()?.as_os_str(), name.as_os_str());
    fs::rename(&target, fixture.0.join(r"right\file.txt"))?;
    fs::write(&target, b"new object")?;
    assert_eq!(
        old.actual_path().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    let current = root.open_file(name)?;
    assert_ne!(old.stamp()?.identity(), current.stamp()?.identity());
    assert_eq!(current.actual_path()?.as_os_str(), name.as_os_str());
    Ok(())
}

#[test]
fn long_path_resolves_and_lists_with_a_grown_name_buffer() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let relative = (0..6).fold(PathBuf::new(), |path, index| {
        path.join(format!("{index}-{}", "Deep".repeat(25)))
    });
    fs::create_dir_all(fixture.0.join(&relative))?;
    let file = relative.join("Last.TXT");
    fs::write(fixture.0.join(&file), b"long path")?;
    let root = BoundRoot::open(&fixture.0)?;
    let opened = root.open_file(&file)?;
    assert_eq!(opened.actual_path()?.as_os_str(), file.as_os_str());
    eprintln!("long path actual name: PASS");
    let listing = root.list_directory(&relative, 1)?;
    assert!(!listing.truncated);
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].name, "Last.TXT");
    Ok(())
}

#[test]
fn short_name_alias_if_available_resolves_to_the_long_name() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let long = OsStr::new("Native listing alias control.txt");
    let path = fixture.0.join(long);
    fs::write(&path, b"alias control")?;
    let root = BoundRoot::open(&fixture.0)?;
    let canonical = root.open_file(Path::new(long))?;
    assert_eq!(canonical.actual_path()?.as_os_str(), long);

    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = [0u16; 1024];
    // SAFETY: path is terminated and the output buffer is live.
    let length =
        unsafe { GetShortPathNameW(path.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) }
            as usize;
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    if length >= buffer.len() {
        return Err(io::Error::other(
            "fixture short path did not fit the buffer",
        ));
    }
    let short = PathBuf::from(OsString::from_wide(&buffer[..length]));
    let short = short
        .file_name()
        .ok_or_else(|| io::Error::other("missing short leaf"))?;
    if short.eq_ignore_ascii_case(long) {
        eprintln!("8.3 control: BLOCKED (no distinct short name on this volume)");
    } else {
        let alias = root.open_file(Path::new(short))?;
        assert_eq!(alias.stamp()?.identity(), canonical.stamp()?.identity());
        assert_eq!(alias.actual_path()?.as_os_str(), long);
        eprintln!("8.3 control: PASS (alias resolved to the long name)");
    }
    let listing = root.list_directory(Path::new(""), 1)?;
    assert!(!listing.truncated);
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].name, long);
    eprintln!("8.3 listing: PASS (returned the long name only)");
    Ok(())
}

#[test]
fn metadata_inspection_reports_actual_paths_from_bound_handles() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let directory = fixture.0.join("Mixed Name");
    fs::create_dir(&directory)?;
    fs::write(directory.join("Entry.TXT"), b"fixture")?;
    let root = BoundRoot::open(&fixture.0)?;
    assert!(
        root.actual_path()?
            .to_string_lossy()
            .starts_with(r"\\?\Volume{")
    );
    let bound_directory = root.open_directory(Path::new("mixed name"))?;
    assert_eq!(bound_directory.actual_path()?.as_os_str(), "Mixed Name");
    let leaf = Path::new(r"Mixed Name\Entry.TXT");
    let direct = root.inspect_entry(Path::new("mixed name/entry.txt"))?;
    let bound = bound_directory.inspect_entry(OsStr::new("entry.txt"))?;
    let file = root.open_file(leaf)?;
    assert_eq!(direct, Some((file.stamp()?.identity(), leaf.to_owned())));
    assert_eq!(direct, bound);
    assert!(
        bound_directory
            .inspect_entry(OsStr::new(r"..\Entry.TXT"))
            .is_err()
    );
    Ok(())
}

#[test]
fn metadata_inspection_distinguishes_absence_from_reparse_refusal() -> io::Result<()> {
    let fixture = Fixture::create()?;
    let project = fixture.0.join("project");
    fs::create_dir(&project)?;
    fs::create_dir(fixture.0.join("outside"))?;
    make_junction(&project)?;
    let root = BoundRoot::open(&project)?;
    for path in [".env", r".config\gh"] {
        assert_eq!(root.inspect_entry(Path::new(path))?, None);
    }
    let directory = root.open_directory(Path::new(""))?;
    let denied = root.inspect_entry(Path::new("junction")).unwrap_err();
    assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);
    let denied = directory.inspect_entry(OsStr::new("junction")).unwrap_err();
    assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);
    fs::remove_dir(project.join("junction"))?;
    Ok(())
}
