use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::mem::{offset_of, size_of_val};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::{from_ref, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Wdk::Storage::FileSystem::{
    FILE_CREATE, FILE_DISPOSITION_INFORMATION, FILE_INFORMATION_CLASS, FILE_NON_DIRECTORY_FILE,
    FILE_RENAME_INFORMATION, FileDispositionInformation, FileRenameInformation,
    NtSetInformationFile,
};
use windows_sys::Win32::Foundation::{GENERIC_WRITE, HANDLE};
use windows_sys::Win32::Storage::FileSystem::DELETE;
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

use crate::path::MAX_COMPONENT_UNITS;

use super::private::SecurityDescriptor;
use super::{
    BoundRoot, FileIdentity, check_status, file_stamp, open_at_with_security, split_child,
};

static NEXT_STAGE: AtomicU32 = AtomicU32::new(0);

impl BoundRoot {
    /// Publish a new regular file without truncating or replacing an entry.
    ///
    /// The parent must already exist. Callers must authorize the target name
    /// (including on-disk aliases) and bound the input size before calling.
    /// `admit` is the last check before publication; an error, including
    /// cancellation or revocation, prevents the rename. A successful return
    /// identifies the object committed by the rename, not a subsequent lookup.
    /// This is not a crash-recovery or durable-directory guarantee.
    pub fn create_new(
        &self,
        path: &Path,
        contents: &[u8],
        admit: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<FileIdentity> {
        let wide: Vec<_> = path.as_os_str().encode_wide().collect();
        let (name, parents) = split_child(&wide)?;
        let directories = self.open_parents(&parents)?;
        let stage = Stage::create(self.parent(&directories), None)?;
        stage.publish(name, contents, admit)
    }

    /// Check the actual destination under the same pinned parent used for
    /// staging and publication. Called before staging and just before the
    /// no-replace rename, with the real relative path and parent identity.
    pub fn create_new_checked(
        &self,
        path: &Path,
        contents: &[u8],
        mut admit: impl FnMut(&Path, FileIdentity) -> io::Result<()>,
    ) -> io::Result<FileIdentity> {
        let wide: Vec<_> = path.as_os_str().encode_wide().collect();
        let (name, parents) = split_child(&wide)?;
        let directories = self.open_parents(&parents)?;
        let root = self.parent(&[]);
        let parent = self.parent(&directories);
        let check = || {
            let mut actual = match directories.split_last() {
                Some((parent, ancestors)) => {
                    super::names::actual_child_path(root, self.parent(ancestors), parent)?
                }
                None => std::path::PathBuf::new(),
            };
            actual.push(OsString::from_wide(name));
            Ok::<_, io::Error>((actual, super::file_identity(parent)?))
        };
        let (actual, id) = check()?;
        admit(&actual, id)?;
        let stage = Stage::create(parent, None)?;
        stage.publish(name, contents, || {
            if check()? != (actual.clone(), id) {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            admit(&actual, id)
        })
    }
}

/// A failed staged operation left cleanup unconfirmed.
#[derive(Debug)]
pub struct StageCleanupError {
    original: io::Error,
    cleanup: io::Error,
}

impl std::fmt::Display for StageCleanupError {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            output,
            "{}; NTFS staging cleanup not confirmed: {}",
            self.original, self.cleanup
        )
    }
}

impl std::error::Error for StageCleanupError {}

pub(super) struct Stage {
    pub(super) file: File,
    cleanup_pending: bool,
}

impl Stage {
    pub(super) fn publish(
        mut self,
        name: &[u16],
        contents: &[u8],
        admit: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<FileIdentity> {
        let result = (|| {
            self.file.write_all(contents)?;
            self.file.sync_all()?;
            let identity = file_stamp(&self.file)?.validate_replaceable()?.identity();
            admit()?;
            rename_new(&self.file, name)?;
            self.cleanup_pending = false;
            Ok(identity)
        })();
        match result {
            Err(error) => Err(self.discard(error)),
            ok => ok,
        }
    }

    pub(super) fn create(parent: &File, security: Option<&SecurityDescriptor>) -> io::Result<Self> {
        for _ in 0..32 {
            let id = (std::process::id()
                .rotate_left(13)
                .wrapping_add(NEXT_STAGE.fetch_add(1, Ordering::Relaxed)))
                & 0x0fff_ffff;
            let name: Vec<_> = format!("N{id:07X}.NXA").encode_utf16().collect();
            match Self::create_named(parent, &name, security) {
                Ok(stage) => return Ok(stage),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "NTFS staging name space exhausted",
        ))
    }

    pub(super) fn create_named(
        parent: &File,
        name: &[u16],
        security: Option<&SecurityDescriptor>,
    ) -> io::Result<Self> {
        // Keep data and delete sharing disabled until publish or cleanup.
        let file = open_at_with_security(
            parent,
            name,
            GENERIC_WRITE | DELETE,
            0,
            FILE_CREATE,
            FILE_NON_DIRECTORY_FILE,
            security,
        )?;
        Ok(Self {
            file,
            cleanup_pending: true,
        })
    }

    pub(super) fn discard(mut self, error: io::Error) -> io::Error {
        let cleanup = disposition(&self.file);
        self.cleanup_pending = false; // The cleanup attempt is reported below.
        match cleanup {
            Ok(()) => error,
            Err(cleanup) => io::Error::new(
                error.kind(),
                StageCleanupError {
                    original: error,
                    cleanup,
                },
            ),
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // The ordinary error path reports failures; this covers unwinding.
        if self.cleanup_pending {
            let _ = disposition(&self.file);
        }
    }
}

pub(super) fn disposition(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFORMATION { DeleteFile: true };
    // SAFETY: FileDispositionInformation consumes FILE_DISPOSITION_INFORMATION.
    unsafe { set_information(file, FileDispositionInformation, &info) }
}

#[repr(C)]
struct RenameInfo {
    flags: u32,
    root_directory: HANDLE,
    name_length: u32,
    name: [u16; MAX_COMPONENT_UNITS + 1],
}

const _: () = {
    assert!(offset_of!(RenameInfo, flags) == offset_of!(FILE_RENAME_INFORMATION, Anonymous));
    assert!(
        offset_of!(RenameInfo, root_directory)
            == offset_of!(FILE_RENAME_INFORMATION, RootDirectory)
    );
    assert!(
        offset_of!(RenameInfo, name_length) == offset_of!(FILE_RENAME_INFORMATION, FileNameLength)
    );
    assert!(offset_of!(RenameInfo, name) == offset_of!(FILE_RENAME_INFORMATION, FileName));
};

fn rename_new(file: &File, name: &[u16]) -> io::Result<()> {
    let mut info = RenameInfo {
        flags: 0, // ReplaceIfExists = FALSE.
        root_directory: null_mut(),
        name_length: size_of_val(name) as u32,
        name: [0; MAX_COMPONENT_UNITS + 1],
    };
    info.name[..name.len()].copy_from_slice(name);
    // SAFETY: RenameInfo has the matching native layout and a full name
    // buffer. Null root and a single component rename inside the stage's
    // own directory, not relative to process cwd.
    unsafe { set_information(file, FileRenameInformation, &info) }
}

// Class and payload must match, and file must have been opened synchronously.
unsafe fn set_information<T>(
    file: &File,
    class: FILE_INFORMATION_CLASS,
    info: &T,
) -> io::Result<()> {
    let mut result = IO_STATUS_BLOCK::default();
    // SAFETY: caller guarantees the payload matches the class and the
    // synchronous handle means these buffers live until completion.
    let status = unsafe {
        NtSetInformationFile(
            file.as_raw_handle(),
            &mut result,
            from_ref(info).cast(),
            size_of_val(info) as u32,
            class,
        )
    };
    check_status(status)
}
