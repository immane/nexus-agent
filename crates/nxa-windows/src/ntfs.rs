//! Handle-relative access to an existing directory on local NTFS.
//!
//! These primitives do not implement tool authorization or command isolation.
//! Callers must enforce protected paths and scope before handing out data.
//! In particular, a requested spelling is not an authorization identity,
//! and a hard link opened for reading may have names outside the root.

mod create;
pub use create::StageCleanupError;
mod directory;
mod names;
mod private;
#[cfg(feature = "mxc-component")]
pub(crate) use private::WRITER_LOCK;

pub use directory::{
    DirectoryEntry, DirectoryListing, MAX_DIRECTORY_SCAN_ENTRIES, OpenedDirectory,
};
#[cfg(feature = "mxc-internal")]
pub(crate) use names::HeldEntry;
#[cfg(feature = "mxc-internal")]
pub(crate) use private::EphemeralFile;
pub use private::{PrivateDirectory, PrivateLease, PrivateRetirement, PrivateWriter};

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::ptr::{from_mut, null, null_mut};
use std::sync::Arc;

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_SYNCHRONOUS_IO_NONALERT,
    NTCREATEFILE_CREATE_DISPOSITION, NTCREATEFILE_CREATE_OPTIONS, NtCreateFile,
};
use windows_sys::Win32::Foundation::{
    INVALID_HANDLE_VALUE, NTSTATUS, OBJ_CASE_INSENSITIVE, OBJ_DONT_REPARSE, RtlNtStatusToDosError,
    STATUS_REPARSE_POINT_ENCOUNTERED, UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_INFO_BY_HANDLE_CLASS, FILE_LIST_DIRECTORY,
    FILE_NAME_OPENED, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FILE_STANDARD_INFO, FILE_TRAVERSE, FileBasicInfo, FileIdInfo,
    FileStandardInfo, GetDriveTypeW, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
    GetVolumeInformationByHandleW, SYNCHRONIZE, VOLUME_NAME_GUID,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;
use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

/// The volume serial and NTFS file ID reported for an open object.
///
/// A file's hard-link names share this identity. It is not a pathname or a
/// durable authorization token: an ID can be reused after deletion.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FileIdentity(u64, [u8; 16]);

impl FileIdentity {
    fn storage_key(self, created: i64) -> String {
        use std::fmt::Write as _;
        let mut key = format!("{:016x}", self.0);
        for byte in self.1 {
            write!(key, "{byte:02x}").expect("writing to a String cannot fail");
        }
        write!(key, "{:016x}", created as u64).expect("writing to a String cannot fail");
        key
    }
}

/// An existing checkout root reached without following any reparse point.
///
/// Directory handles in the path do not share delete access and remain live
/// while the root or a file opened through it is in use. Use short-lived
/// bindings rather than pinning unrelated directories for an entire session.
pub struct BoundRoot {
    directories: Arc<[File]>,
    root_name: Box<[u16]>,
    identity: FileIdentity,
}

impl BoundRoot {
    pub(crate) fn storage_key(&self) -> io::Result<String> {
        // An NTFS ID may be reused after deletion. Include creation time,
        // which is unchanged by renaming the bound workspace.
        let created = basic_info(self.parent(&[]))?.CreationTime;
        Ok(self.identity().storage_key(created))
    }

    /// Open an absolute drive-letter path on a fixed NTFS volume. The drive
    /// root alone is not a project root. UNC and device paths are unsupported.
    pub fn open(path: &Path) -> io::Result<Self> {
        let wide: Vec<_> = path.as_os_str().encode_wide().collect();
        let (drive, components) = crate::path::absolute(&wide)?;
        let (&root_name, _) = components.split_last().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "a project directory below the NTFS volume root is required",
            )
        })?;
        let drive_path = format!("{}:\\", char::from(drive));
        let drive_name = [u16::from(drive), u16::from(b':'), u16::from(b'\\'), 0];
        // SAFETY: the drive-letter root is a terminated Win32 path.
        if unsafe { GetDriveTypeW(drive_name.as_ptr()) } != DRIVE_FIXED {
            return Err(nonlocal_volume());
        }
        let volume = OpenOptions::new()
            .access_mode(FILE_TRAVERSE | FILE_READ_ATTRIBUTES | SYNCHRONIZE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(drive_path)?;
        require_fixed_ntfs(&volume)?;
        let mut directories = vec![volume];
        walk_directories(&mut directories, &components)?;
        let identity = file_identity(directories.last().expect("volume handle is retained"))?;
        Ok(Self {
            directories: directories.into(),
            root_name: root_name.into(),
            identity,
        })
    }

    pub fn identity(&self) -> FileIdentity {
        self.identity
    }

    /// Match a directory by object identity against this root and its
    /// retained ancestors, rather than by path spelling.
    pub(crate) fn has_ancestor(&self, identity: FileIdentity) -> io::Result<bool> {
        for directory in self.directories.iter().rev() {
            if file_identity(directory)? == identity {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The bound root's normalized volume-GUID path, from its handle.
    pub fn actual_path(&self) -> io::Result<PathBuf> {
        names::root_path(self.parent(&[]))
    }

    /// Open the unnamed data stream of a regular file by a literal path
    /// relative to this root. This does not grant write or delete access.
    pub fn open_file(&self, path: &Path) -> io::Result<OpenedFile> {
        let wide: Vec<_> = path.as_os_str().encode_wide().collect();
        let (name, parents) = split_child(&wide)?;
        let directories = self.open_parents(&parents)?;
        let file = open_regular_file(self.parent(&directories), name)?;
        Ok(OpenedFile {
            file,
            _directories: directories,
            _root: Arc::clone(&self.directories),
        })
    }

    #[cfg(feature = "mxc-internal")]
    pub(crate) fn hold_file_for_read(&self, name: &Path) -> io::Result<OpenedFile> {
        let wide: Vec<_> = name.as_os_str().encode_wide().collect();
        let (leaf, parents) = split_child(&wide)?;
        if !parents.is_empty() {
            return Err(unsupported_entry());
        }
        let file = open_at(
            self.parent(&[]),
            leaf,
            FILE_READ_DATA,
            FILE_SHARE_READ,
            FILE_OPEN,
            FILE_NON_DIRECTORY_FILE,
        )?;
        Ok(OpenedFile {
            file: check_opened_type(file, false)?,
            _directories: Vec::new(),
            _root: Arc::clone(&self.directories),
        })
    }

    fn open_parents(&self, parents: &[&[u16]]) -> io::Result<Vec<File>> {
        let mut directories = Vec::with_capacity(parents.len());
        for child in parents {
            directories.push(open_directory(self.parent(&directories), child, false)?);
        }
        Ok(directories)
    }

    fn parent<'a>(&'a self, binding: &'a [File]) -> &'a File {
        binding
            .last()
            .unwrap_or_else(|| self.directories.last().expect("volume handle is retained"))
    }
}

fn split_child(wide: &[u16]) -> io::Result<(&[u16], Vec<&[u16]>)> {
    let mut components = crate::path::relative(wide)?;
    if components
        .iter()
        .any(|part| crate::path::is_staging_name(part))
    {
        return Err(staging_name_reserved());
    }
    let name = components.pop().expect("path has a normal component");
    Ok((name, components))
}

/// A read-only file handle with its directory walk kept alive.
pub struct OpenedFile {
    file: File,
    _directories: Vec<File>,
    _root: Arc<[File]>,
}

impl OpenedFile {
    /// Recover the actual on-disk spelling of the opened path relative to
    /// the bound root. Fails if the current name cannot be matched to the
    /// held parent. This observation is not an authorization or a lock.
    pub fn actual_path(&self) -> io::Result<PathBuf> {
        let root = self._root.last().expect("volume handle is retained");
        let parent = self._directories.last().unwrap_or(root);
        names::actual_child_path(root, parent, &self.file)
    }

    /// Read identity, link count and change indicators from this handle,
    /// not by reopening the requested path.
    pub fn stamp(&self) -> io::Result<FileStamp> {
        file_stamp(&self.file)
    }
}

fn file_stamp(file: &File) -> io::Result<FileStamp> {
    let basic = basic_info(file)?;
    // SAFETY: FileStandardInfo writes a FILE_STANDARD_INFO result.
    let standard: FILE_STANDARD_INFO = unsafe { query(file, FileStandardInfo)? };
    if standard.Directory || basic.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(unsupported_entry());
    }
    let size = u64::try_from(standard.EndOfFile)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid NTFS file length"))?;
    Ok(FileStamp {
        identity: file_identity(file)?,
        links: standard.NumberOfLinks,
        delete_pending: standard.DeletePending,
        size,
        attributes: basic.FileAttributes,
        last_write: basic.LastWriteTime,
        change_time: basic.ChangeTime,
    })
}

impl Read for OpenedFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl Seek for OpenedFile {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

/// A point-in-time observation, not a lock or a proof of unchanged contents.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FileStamp {
    identity: FileIdentity,
    links: u32,
    delete_pending: bool,
    size: u64,
    attributes: u32,
    last_write: i64,
    change_time: i64,
}

impl FileStamp {
    pub fn identity(self) -> FileIdentity {
        self.identity
    }

    #[cfg(feature = "mxc-internal")]
    pub(crate) fn size(self) -> u64 {
        self.size
    }

    /// A conservative read policy can refuse files that may have other names.
    pub fn has_single_link(self) -> bool {
        self.links == 1 && !self.delete_pending
    }

    /// Reject objects that fail the initial replacement checks. This is not
    /// permission to commit: a writer must still revalidate the name and stamp
    /// at commit and handle security descriptors and other metadata.
    pub fn validate_replaceable(self) -> io::Result<Self> {
        if !self.has_single_link() || self.attributes & FILE_ATTRIBUTE_READONLY != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "NTFS replacement requires one live link and no read-only attribute",
            ));
        }
        Ok(self)
    }
}

fn walk_directories(directories: &mut Vec<File>, components: &[&[u16]]) -> io::Result<()> {
    for component in components {
        let parent = directories.last().expect("volume handle is retained");
        directories.push(open_directory(parent, component, false)?);
    }
    Ok(())
}

fn open_directory(parent: &File, component: &[u16], list: bool) -> io::Result<File> {
    let access = if list {
        FILE_LIST_DIRECTORY
    } else {
        FILE_TRAVERSE
    };
    let file = open_at(
        parent,
        component,
        access,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        FILE_OPEN,
        FILE_DIRECTORY_FILE,
    )?;
    check_opened_type(file, true)
}

fn open_regular_file(parent: &File, component: &[u16]) -> io::Result<File> {
    let file = open_at(
        parent,
        component,
        FILE_READ_DATA,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        FILE_OPEN,
        FILE_NON_DIRECTORY_FILE,
    )?;
    check_opened_type(file, false)
}

fn open_metadata_entry(parent: &File, component: &[u16]) -> io::Result<File> {
    let file = open_at(
        parent,
        component,
        0, // open_at adds read-attributes and synchronize.
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        FILE_OPEN,
        0,
    )?;
    if basic_info(&file)?.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(unsupported_entry());
    }
    Ok(file)
}

fn check_opened_type(file: File, directory: bool) -> io::Result<File> {
    let bits = basic_info(&file)?.FileAttributes;
    if bits & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (bits & FILE_ATTRIBUTE_DIRECTORY != 0) != directory
    {
        return Err(unsupported_entry());
    }
    Ok(file)
}

// Names come only from the component parser or the private staging generator.
fn open_at(
    parent: &File,
    component: &[u16],
    access: u32,
    share: u32,
    disposition: NTCREATEFILE_CREATE_DISPOSITION,
    options: NTCREATEFILE_CREATE_OPTIONS,
) -> io::Result<File> {
    open_at_with_security(parent, component, access, share, disposition, options, None)
}

fn open_at_with_security(
    parent: &File,
    component: &[u16],
    access: u32,
    share: u32,
    disposition: NTCREATEFILE_CREATE_DISPOSITION,
    options: NTCREATEFILE_CREATE_OPTIONS,
    security: Option<&private::SecurityDescriptor>,
) -> io::Result<File> {
    let bytes = size_of_val(component) as u16;
    let name = UNICODE_STRING {
        Length: bytes,
        MaximumLength: bytes,
        Buffer: component.as_ptr().cast_mut(),
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: parent.as_raw_handle(),
        ObjectName: &name,
        Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
        SecurityDescriptor: security.map_or(null(), private::SecurityDescriptor::as_ptr),
        ..Default::default()
    };
    let mut result = IO_STATUS_BLOCK::default();
    let mut raw = null_mut();
    // SAFETY: all inputs and result slots live until the synchronous open
    // finishes. NtCreateFile reads (but does not modify) the name and opens
    // exactly one literal child relative to the live directory handle.
    let status = unsafe {
        NtCreateFile(
            &mut raw,
            access | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
            &attributes,
            &mut result,
            null(),
            FILE_ATTRIBUTE_NORMAL,
            share,
            disposition,
            options | FILE_SYNCHRONOUS_IO_NONALERT,
            null(),
            0,
        )
    };
    check_status(status)?;
    if raw.is_null() || raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::other("NTFS open did not return a file handle"));
    }
    // SAFETY: success transfers ownership of this handle to the caller;
    // File closes it even when subsequent validation fails.
    Ok(unsafe { File::from_raw_handle(raw) })
}

fn check_status(status: NTSTATUS) -> io::Result<()> {
    if status == STATUS_REPARSE_POINT_ENCOUNTERED {
        return Err(unsupported_entry());
    }
    if status < 0 {
        // SAFETY: this conversion takes only the returned NTSTATUS value.
        return Err(io::Error::from_raw_os_error(
            unsafe { RtlNtStatusToDosError(status) } as i32,
        ));
    }
    Ok(())
}

fn require_fixed_ntfs(volume: &File) -> io::Result<()> {
    let bits = basic_info(volume)?.FileAttributes;
    if bits & FILE_ATTRIBUTE_REPARSE_POINT != 0 || bits & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(unsupported_entry());
    }
    const VOLUME_ROOT_LEN: usize = 49; // `\\?\Volume{GUID}\` without NUL.
    let mut opened = [0u16; VOLUME_ROOT_LEN + 1];
    // SAFETY: the file handle and bounded output buffer are live. GUID
    // volume names are not available for network shares.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            volume.as_raw_handle(),
            opened.as_mut_ptr(),
            opened.len() as u32,
            VOLUME_NAME_GUID | FILE_NAME_OPENED,
        )
    } as usize;
    // Refuse drive aliases targeting a subdirectory. Normalize the volume
    // root's trailing separator in the buffer passed to GetDriveTypeW.
    if length == VOLUME_ROOT_LEN - 1 && opened[length - 1] == u16::from(b'}') {
        opened[length] = u16::from(b'\\');
        opened[length + 1] = 0;
    } else if length != VOLUME_ROOT_LEN || opened[length - 1] != u16::from(b'\\') {
        return Err(nonlocal_volume());
    }
    // SAFETY: successful GetFinalPathNameByHandleW returned a terminated root.
    if unsafe { GetDriveTypeW(opened.as_ptr()) } != DRIVE_FIXED {
        return Err(nonlocal_volume());
    }
    let mut filesystem = [0u16; 16];
    // SAFETY: query the filesystem name on the opened volume, with no other
    // optional outputs requested.
    if unsafe {
        GetVolumeInformationByHandleW(
            volume.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            filesystem.as_mut_ptr(),
            filesystem.len() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if !filesystem.starts_with(&[78, 84, 70, 83, 0]) {
        return Err(nonlocal_volume());
    }
    Ok(())
}

fn basic_info(file: &File) -> io::Result<FILE_BASIC_INFO> {
    // SAFETY: FileBasicInfo writes a FILE_BASIC_INFO result.
    unsafe { query(file, FileBasicInfo) }
}

fn file_identity(file: &File) -> io::Result<FileIdentity> {
    // SAFETY: FileIdInfo writes a FILE_ID_INFO result.
    let info: FILE_ID_INFO = unsafe { query(file, FileIdInfo)? };
    Ok(FileIdentity(
        info.VolumeSerialNumber,
        info.FileId.Identifier,
    ))
}

/// The information class must match the Win32 result structure `T`.
unsafe fn query<T: Default>(file: &File, class: FILE_INFO_BY_HANDLE_CLASS) -> io::Result<T> {
    let mut result = T::default();
    // SAFETY: the caller guarantees the structure matches the class. The
    // file and writable output are live and the buffer size matches T.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            class,
            from_mut(&mut result).cast(),
            size_of::<T>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(result)
}

fn nonlocal_volume() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "a fixed local NTFS volume is required",
    )
}

fn unsupported_entry() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "unexpected entry type or NTFS reparse point",
    )
}

fn staging_name_reserved() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "NTFS staging name is reserved",
    )
}
