//! Fixed, disposable probes. None of these replacement paths is a tool API.

use std::fs::{self, File, FileTimes, OpenOptions};
use std::io::{self, Read, Write};
use std::mem::{offset_of, size_of_val};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{FileTimesExt, MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{from_ref, null_mut};
use std::time::{Duration, UNIX_EPOCH};

use nxa_windows::ntfs::{BoundRoot, FileIdentity};
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_RENAME_INFORMATION, FILE_RENAME_POSIX_SEMANTICS, FILE_RENAME_REPLACE_IF_EXISTS,
    FileRenameInformationEx, NtSetInformationFile,
};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_SHARING_VIOLATION,
    ERROR_UNABLE_TO_REMOVE_REPLACED, HANDLE, LocalFree, RtlNtStatusToDosError,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT,
    SetSecurityInfo,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetFileSecurityW, GetSecurityDescriptorDacl,
    PROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfo, ReplaceFileW, SYNCHRONIZE,
    SetFileInformationByHandle, WRITE_DAC,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

use super::Fixture;

const TARGET: &str = "target.txt";
const STAGE: &str = "stage.txt";
const BACKUP: &str = "backup.txt";
const STREAM: &str = "target.txt:nxa-probe";
const ORIGINAL: &[u8] = b"original fixture";
const EDITED_IN_PLACE: &[u8] = b"modified fixture";
const REPLACEMENT: &[u8] = b"replacement fixture";
const NEW_ENTRY: &[u8] = b"concurrent fixture";
const STREAM_BYTES: &[u8] = b"named stream fixture";

struct Files {
    root: BoundRoot,
    fixture: Fixture,
}

impl Files {
    fn new() -> io::Result<Self> {
        let fixture = Fixture::create()?;
        fs::write(fixture.0.join(TARGET), ORIGINAL)?;
        fs::write(fixture.0.join(STAGE), REPLACEMENT)?;
        let root = BoundRoot::open(&fixture.0)?;
        Ok(Self { root, fixture })
    }

    fn path(&self, leaf: &str) -> PathBuf {
        self.fixture.0.join(leaf)
    }

    fn identity(&self, leaf: &str) -> io::Result<FileIdentity> {
        Ok(self.root.open_file(Path::new(leaf))?.stamp()?.identity())
    }

    fn hold_target(&self, share_delete: bool) -> io::Result<File> {
        let share = FILE_SHARE_READ | if share_delete { FILE_SHARE_DELETE } else { 0 };
        OpenOptions::new()
            .read(true)
            .share_mode(share)
            .open(self.path(TARGET))
    }

    fn verify_write_blocked(&self) {
        let attempt = OpenOptions::new().write(true).open(self.path(TARGET));
        assert_eq!(
            attempt
                .expect_err("target guard did not block a competing write open")
                .raw_os_error(),
            Some(ERROR_SHARING_VIOLATION as i32)
        );
    }

    fn replace(&self, method: Method) -> io::Result<()> {
        match method {
            Method::ReplaceFile => {
                let target = wide_z(&self.path(TARGET));
                let stage = wide_z(&self.path(STAGE));
                let backup = wide_z(&self.path(BACKUP));
                // SAFETY: all paths are terminated, disposable files on the
                // same volume. Never ignore metadata merge errors.
                if unsafe {
                    ReplaceFileW(
                        target.as_ptr(),
                        stage.as_ptr(),
                        backup.as_ptr(),
                        0,
                        null_mut(),
                        null_mut(),
                    )
                } == 0
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            }
            Method::RenameEx => rename_ex(&self.path(STAGE)),
        }
    }

    fn verify_blocked(&self, target: FileIdentity, stage: FileIdentity) -> io::Result<()> {
        assert_eq!(self.identity(TARGET)?, target);
        assert_eq!(self.identity(STAGE)?, stage);
        assert_eq!(fs::read(self.path(TARGET))?, ORIGINAL);
        assert_eq!(fs::read(self.path(STAGE))?, REPLACEMENT);
        assert!(!self.path(BACKUP).try_exists()?);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum Method {
    ReplaceFile,
    RenameEx,
}

#[test]
fn replace_file_preserves_fixture_dacl_and_named_stream() -> io::Result<()> {
    let files = Files::new()?;
    let target = files.path(TARGET);
    let stage = files.path(STAGE);
    set_fixture_dacl(&target)?;
    OpenOptions::new()
        .write(true)
        .open(&target)?
        .set_times(FileTimes::new().set_created(UNIX_EPOCH + Duration::from_secs(946_684_800)))?;
    let original_dacl = dacl(&target)?;
    assert_ne!(original_dacl, dacl(&stage)?, "DACL control is not distinct");
    let original_time = fs::metadata(&target)?.creation_time();
    assert_ne!(original_time, fs::metadata(&stage)?.creation_time());
    let original_id = files.identity(TARGET)?;
    let stage_id = files.identity(STAGE)?;
    fs::write(files.path(STREAM), STREAM_BYTES)?;

    files.replace(Method::ReplaceFile)?;
    assert_eq!(files.identity(TARGET)?, stage_id);
    assert_eq!(files.identity(BACKUP)?, original_id);
    assert_eq!(fs::read(&target)?, REPLACEMENT);
    assert_eq!(fs::read(files.path(BACKUP))?, ORIGINAL);
    assert_eq!(dacl(&target)?, original_dacl);
    assert_eq!(fs::metadata(&target)?.creation_time(), original_time);
    assert_eq!(fs::read(files.path(STREAM))?, STREAM_BYTES);
    assert!(!stage.try_exists()?);
    eprintln!("ReplaceFileW: distinct DACL, creation time, and named stream preserved");
    Ok(())
}

#[test]
fn replace_file_refuses_target_without_delete_sharing() -> io::Result<()> {
    check_no_delete_sharing(Method::ReplaceFile)
}

#[test]
fn rename_ex_refuses_target_without_delete_sharing() -> io::Result<()> {
    check_no_delete_sharing(Method::RenameEx)
}

fn check_no_delete_sharing(method: Method) -> io::Result<()> {
    let files = Files::new()?;
    fs::write(files.path(STREAM), STREAM_BYTES)?;
    let target = files.identity(TARGET)?;
    let stage = files.identity(STAGE)?;
    let hold = files.hold_target(false)?;
    files.verify_write_blocked();
    let result = files.replace(method);
    eprintln!("{method:?} / no delete sharing: {result:?}");
    drop(hold);
    files.verify_blocked(target, stage)?;
    assert_eq!(fs::read(files.path(STREAM))?, STREAM_BYTES);
    let error = result.expect_err("replacement bypassed the no-delete-share target guard");
    let code = error.raw_os_error().map(|code| code as u32);
    assert!(
        matches!(
            code,
            Some(ERROR_SHARING_VIOLATION | ERROR_ACCESS_DENIED | ERROR_UNABLE_TO_REMOVE_REPLACED)
        ),
        "unexpected error: {error}"
    );
    Ok(())
}

#[test]
fn rename_ex_positive_control_with_delete_sharing_keeps_old_handle() -> io::Result<()> {
    let files = Files::new()?;
    let original = files.identity(TARGET)?;
    let stage = files.identity(STAGE)?;
    let mut held = files.hold_target(true)?;
    files.replace(Method::RenameEx)?;

    assert_ne!(stage, original);
    assert_eq!(files.identity(TARGET)?, stage);
    let mut bytes = Vec::new();
    held.read_to_end(&mut bytes)?;
    assert_eq!(bytes, ORIGINAL);
    assert_eq!(fs::read(files.path(TARGET))?, REPLACEMENT);
    assert!(!files.path(STAGE).try_exists()?);
    eprintln!("RenameEx / delete sharing: name changed while the old handle still read old bytes");
    Ok(())
}

#[test]
fn replace_file_uses_the_current_entry_not_the_observed_identity() -> io::Result<()> {
    check_changed_entry(Method::ReplaceFile)
}

#[test]
fn rename_ex_uses_the_current_entry_not_the_observed_identity() -> io::Result<()> {
    check_changed_entry(Method::RenameEx)
}

fn check_changed_entry(method: Method) -> io::Result<()> {
    let files = Files::new()?;
    let target = files.path(TARGET);
    let original_path = files.path("original.txt");
    let original_id = files.identity(TARGET)?;
    let stage = files.identity(STAGE)?;
    let mut held = files.hold_target(true)?;
    files.verify_write_blocked();

    // Schedule a host rename between validation and commit without relying
    // on timing or changing any ACLs.
    fs::rename(&target, &original_path)?;
    fs::write(&target, NEW_ENTRY)?;
    let new_id = files.identity(TARGET)?;
    assert_ne!(new_id, original_id);

    files.replace(method)?;
    assert_eq!(files.identity(TARGET)?, stage);
    assert_eq!(fs::read(&target)?, REPLACEMENT);
    assert_eq!(files.identity("original.txt")?, original_id);
    assert_eq!(fs::read(&original_path)?, ORIGINAL);
    let mut bytes = Vec::new();
    held.read_to_end(&mut bytes)?;
    assert_eq!(bytes, ORIGINAL);
    if matches!(method, Method::ReplaceFile) {
        assert_eq!(files.identity(BACKUP)?, new_id);
        assert_eq!(fs::read(files.path(BACKUP))?, NEW_ENTRY);
    } else {
        assert!(!files.path(BACKUP).try_exists()?);
    }
    eprintln!("{method:?}: the write guard held an old object, not the current name");
    Ok(())
}

#[test]
fn precommit_refuses_changed_bytes_at_the_same_file_id() -> io::Result<()> {
    let files = Files::new()?;
    let target = files.path(TARGET);
    let observed = files.identity(TARGET)?;
    let planned = fs::read(&target)?;
    let modified = fs::metadata(&target)?.modified()?;
    assert_eq!(planned, ORIGINAL);
    assert_eq!(planned.len(), EDITED_IN_PLACE.len());
    assert_ne!(planned, EDITED_IN_PLACE);

    // An ordinary in-place write changes the bytes without changing the file
    // ID or size. Restore the last-write time as a separate negative control.
    let mut writer = OpenOptions::new().write(true).open(&target)?;
    writer.write_all(EDITED_IN_PLACE)?;
    writer.set_times(FileTimes::new().set_modified(modified))?;
    drop(writer);
    let current = fs::metadata(&target)?;
    assert_eq!(current.len(), planned.len() as u64);
    assert_eq!(current.modified()?, modified);
    assert_eq!(files.identity(TARGET)?, observed);

    let denied = check_precommit(&files, observed, &planned, || {
        panic!("a stale snapshot reached the admission callback")
    })?;
    assert_eq!(denied, Precommit::StaleContents);
    verify_discarded(&files, observed, EDITED_IN_PLACE)?;
    eprintln!("stale bytes refused at the same file ID, size, and last-write time");
    Ok(())
}

#[test]
fn precommit_refuses_a_different_file_id_even_if_bytes_match() -> io::Result<()> {
    let files = Files::new()?;
    let target = files.path(TARGET);
    let old_path = files.path("original.txt");
    let observed = files.identity(TARGET)?;
    let planned = fs::read(&target)?;
    fs::rename(&target, &old_path)?;
    fs::write(&target, &planned)?;
    let current = files.identity(TARGET)?;
    assert_ne!(observed, current);
    assert_eq!(fs::read(&target)?, planned);

    let denied = check_precommit(&files, observed, &planned, || {
        panic!("a rebind reached the admission callback")
    })?;
    assert_eq!(denied, Precommit::StaleIdentity);
    verify_discarded(&files, current, &planned)?;
    assert_eq!(files.identity("original.txt")?, observed);
    assert_eq!(fs::read(&old_path)?, planned);
    eprintln!("same bytes at a different file ID refused before admission");
    Ok(())
}

#[test]
fn precommit_revocation_discards_stage_without_touching_target() -> io::Result<()> {
    let files = Files::new()?;
    let target = files.path(TARGET);
    let observed = files.identity(TARGET)?;
    let planned = fs::read(&target)?;
    let before_dacl = dacl(&target)?;
    fs::write(files.path(STREAM), STREAM_BYTES)?;
    let mut admitted = false;
    let denied = check_precommit(&files, observed, &planned, || {
        admitted = true;
        files.verify_write_blocked();
        assert_eq!(fs::read(files.path(STAGE))?, REPLACEMENT);
        Err(io::ErrorKind::PermissionDenied.into())
    })?;
    assert!(admitted, "the unchanged target did not reach admission");
    assert_eq!(denied, Precommit::Revoked);
    verify_discarded(&files, observed, ORIGINAL)?;
    assert_eq!(dacl(&target)?, before_dacl);
    assert_eq!(fs::read(files.path(STREAM))?, STREAM_BYTES);
    eprintln!("late admission denial discarded the stage without changing the target");
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum Precommit {
    StaleIdentity,
    StaleContents,
    Revoked,
}

// Test only. This shows what can be checked under a guard and what a
// rejected attempt leaves behind. It never releases the guard to publish.
fn check_precommit(
    files: &Files,
    observed: FileIdentity,
    expected: &[u8],
    admit: impl FnOnce() -> io::Result<()>,
) -> io::Result<Precommit> {
    let stage = OpenOptions::new()
        .access_mode(DELETE | SYNCHRONIZE)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(files.path(STAGE))?;
    let mut hold = files.hold_target(false)?;
    files.verify_write_blocked();
    let denied = if files.identity(TARGET)? != observed {
        Precommit::StaleIdentity
    } else {
        let mut actual = Vec::new();
        (&mut hold)
            .take(expected.len() as u64 + 1)
            .read_to_end(&mut actual)?;
        if actual != expected {
            Precommit::StaleContents
        } else {
            match admit() {
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Precommit::Revoked,
                Err(error) => return Err(error),
                Ok(()) => return Err(io::Error::other("fixture is not allowed to publish")),
            }
        }
    };
    discard_stage(stage)?;
    Ok(denied)
}

fn discard_stage(stage: File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the live stage handle has DELETE access, and the supplied
    // payload matches FileDispositionInfo. It marks the held entry for
    // removal on close without opening its name again.
    if unsafe {
        SetFileInformationByHandle(
            stage.as_raw_handle(),
            FileDispositionInfo,
            from_ref(&info).cast(),
            size_of_val(&info) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    drop(stage);
    Ok(())
}

fn verify_discarded(files: &Files, identity: FileIdentity, bytes: &[u8]) -> io::Result<()> {
    assert_eq!(files.identity(TARGET)?, identity);
    assert_eq!(fs::read(files.path(TARGET))?, bytes);
    assert!(!files.path(STAGE).try_exists()?);
    assert!(!files.path(BACKUP).try_exists()?);
    Ok(())
}

#[repr(C)]
struct RenameInfo {
    flags: u32,
    root: HANDLE,
    bytes: u32,
    name: [u16; 16],
}

const _: () = {
    assert!(offset_of!(RenameInfo, flags) == offset_of!(FILE_RENAME_INFORMATION, Anonymous));
    assert!(offset_of!(RenameInfo, root) == offset_of!(FILE_RENAME_INFORMATION, RootDirectory));
    assert!(offset_of!(RenameInfo, bytes) == offset_of!(FILE_RENAME_INFORMATION, FileNameLength));
    assert!(offset_of!(RenameInfo, name) == offset_of!(FILE_RENAME_INFORMATION, FileName));
};

fn rename_ex(stage: &Path) -> io::Result<()> {
    let file = OpenOptions::new()
        .access_mode(DELETE | SYNCHRONIZE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(stage)?;
    let name: Vec<_> = TARGET.encode_utf16().collect();
    let mut info = RenameInfo {
        flags: FILE_RENAME_REPLACE_IF_EXISTS | FILE_RENAME_POSIX_SEMANTICS,
        root: null_mut(),
        bytes: size_of_val(name.as_slice()) as u32,
        name: [0; 16],
    };
    info.name[..name.len()].copy_from_slice(&name);
    let mut result = IO_STATUS_BLOCK::default();
    // SAFETY: synchronous stage handle, live result buffer, and the matched
    // rename layout. Only the fixed fixture leaf in the same directory is used.
    let status = unsafe {
        NtSetInformationFile(
            file.as_raw_handle(),
            &mut result,
            from_ref(&info).cast(),
            size_of_val(&info) as u32,
            FileRenameInformationEx,
        )
    };
    if status < 0 {
        // SAFETY: conversion takes only the returned NTSTATUS.
        return Err(io::Error::from_raw_os_error(
            unsafe { RtlNtStatusToDosError(status) } as i32,
        ));
    }
    Ok(())
}

fn wide_z(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn set_fixture_dacl(path: &Path) -> io::Result<()> {
    let file = OpenOptions::new().access_mode(WRITE_DAC).open(path)?;
    // Owner Rights gives the creating user full control, while the protected
    // DACL makes this fixture distinguishable from a normally inherited stage.
    let sddl: Vec<_> = "D:P(A;;FA;;;OW)(A;;FA;;;SY)"
        .encode_utf16()
        .chain([0])
        .collect();
    let mut descriptor = null_mut();
    // SAFETY: SDDL is terminated and the output slot is live.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let result = (|| {
        let mut present = 0;
        let mut dacl = null_mut();
        let mut defaulted = 0;
        // SAFETY: the parsed descriptor and all output slots are live.
        if unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        if present == 0 || dacl.is_null() {
            return Err(io::Error::other(
                "the fixture descriptor did not supply a DACL",
            ));
        }
        // SAFETY: Write-DAC handle and DACL inside the live descriptor are
        // valid. Only the fixture's DACL is set.
        let code = unsafe {
            SetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                dacl,
                null_mut(),
            )
        };
        if code != 0 {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        Ok(())
    })();
    // SAFETY: ConvertStringSecurityDescriptorToSecurityDescriptorW allocated this descriptor.
    unsafe { LocalFree(descriptor) };
    result
}

fn dacl(path: &Path) -> io::Result<Vec<u32>> {
    let path = wide_z(path);
    let mut needed = 0;
    // SAFETY: a null buffer with size zero queries the required size.
    let sized = unsafe {
        GetFileSecurityW(
            path.as_ptr(),
            DACL_SECURITY_INFORMATION,
            null_mut(),
            0,
            &mut needed,
        )
    };
    if sized != 0 {
        return Err(io::Error::other("unexpected fixture DACL size result"));
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) || needed == 0 {
        return Err(error);
    }
    let mut buffer = vec![0; (needed as usize).div_ceil(size_of::<u32>())];
    // SAFETY: buffer is DWORD-aligned and holds the requested byte length.
    if unsafe {
        GetFileSecurityW(
            path.as_ptr(),
            DACL_SECURITY_INFORMATION,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(buffer)
}
