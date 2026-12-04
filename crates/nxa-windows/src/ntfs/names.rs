use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::{
    FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW, VOLUME_NAME_GUID, VOLUME_NAME_NONE,
};

use super::{BoundRoot, FileIdentity, file_identity, open_metadata_entry, split_child};

#[cfg(any(feature = "mxc-internal", feature = "mxc-component"))]
use windows_sys::Win32::Storage::FileSystem::VOLUME_NAME_DOS;
#[cfg(feature = "mxc-internal")]
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_READ_DATA, FILE_SHARE_READ, FILE_SHARE_WRITE,
};

const MAX_PATH_BUFFER: usize = 32_768;

pub(super) fn root_path(file: &File) -> io::Result<PathBuf> {
    normalized_name(file, VOLUME_NAME_GUID)
}

impl BoundRoot {
    /// Inspect an entry without reading its data or following reparse points.
    /// Missing entries return `None`; an uninspectable entry is an error.
    pub fn inspect_entry(&self, path: &Path) -> io::Result<Option<(FileIdentity, PathBuf)>> {
        let wide: Vec<_> = path.as_os_str().encode_wide().collect();
        let (leaf, parents) = split_child(&wide)?;
        let directories = match self.open_parents(&parents) {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(None);
            }
            result => result?,
        };
        inspect_child(self.parent(&[]), self.parent(&directories), leaf)
    }
}

#[cfg(feature = "mxc-internal")]
impl BoundRoot {
    /// Ordinary drive-letter spelling for a name-based MXC handoff.
    pub(crate) fn dos_path(&self) -> io::Result<PathBuf> {
        dos_path(self.parent(&[]))
    }

    pub(crate) fn hold_entry(&self, path: &Path) -> io::Result<Option<HeldEntry>> {
        let wide: Vec<_> = path.as_os_str().encode_wide().collect();
        let (leaf, parents) = split_child(&wide)?;
        let directories = match self.open_parents(&parents) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        let parent = self.parent(&directories);
        // Attribute-only access does not participate in sharing checks.
        // Request a data handle (list access for a directory), without
        // delete sharing, but never read protected data through it.
        let entry = match super::open_at(
            parent,
            leaf,
            FILE_READ_DATA,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            windows_sys::Wdk::Storage::FileSystem::FILE_OPEN,
            0,
        ) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        if super::basic_info(&entry)?.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(super::unsupported_entry());
        }
        Ok(Some(HeldEntry {
            identity: file_identity(&entry)?,
            relative: actual_child_path(self.parent(&[]), parent, &entry)?,
            _entry: entry,
            _parents: directories,
        }))
    }
}

#[cfg(feature = "mxc-internal")]
pub(crate) struct HeldEntry {
    pub(crate) identity: FileIdentity,
    pub(crate) relative: PathBuf,
    _entry: File,
    _parents: Vec<File>,
}

#[cfg(any(feature = "mxc-internal", feature = "mxc-component"))]
pub(super) fn dos_path(file: &File) -> io::Result<PathBuf> {
    let path = normalized_name(file, VOLUME_NAME_DOS)?;
    let text = path.to_str().ok_or_else(changed_name)?;
    let dos = text.strip_prefix(r"\\?\").ok_or_else(changed_name)?;
    let wide: Vec<_> = dos.encode_utf16().collect();
    crate::path::absolute(&wide)?;
    Ok(PathBuf::from(dos))
}

pub(super) fn inspect_child(
    root: &File,
    parent: &File,
    leaf: &[u16],
) -> io::Result<Option<(FileIdentity, PathBuf)>> {
    let entry = match open_metadata_entry(parent, leaf) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let actual = actual_child_path(root, parent, &entry)?;
    Ok(Some((file_identity(&entry)?, actual)))
}

pub(super) fn actual_child_path(root: &File, parent: &File, child: &File) -> io::Result<PathBuf> {
    let parent_path = normalized_name(parent, VOLUME_NAME_NONE)?;
    let child_path = match normalized_name(child, VOLUME_NAME_NONE) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(changed_name()),
        result => result?,
    };
    let leaf = strip_bound_prefix(&child_path, &parent_path)?;
    let leaf: Vec<_> = leaf.as_os_str().encode_wide().collect();
    let (_, components) = split_child(&leaf)?;
    if !components.is_empty() {
        return Err(changed_name());
    }
    let current = match open_metadata_entry(parent, &leaf) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(changed_name()),
        result => result?,
    };
    if file_identity(&current)? != file_identity(child)? {
        return Err(changed_name());
    }

    let root_path = if std::ptr::eq(root, parent) {
        parent_path
    } else {
        normalized_name(root, VOLUME_NAME_NONE)?
    };
    let relative = strip_bound_prefix(&child_path, &root_path)?;
    // Recheck the true spelling, not just the caller's alias, for reserved
    // stage names and components this implementation cannot address safely.
    let relative_wide: Vec<_> = relative.as_os_str().encode_wide().collect();
    split_child(&relative_wide)?;
    Ok(relative.to_owned())
}

fn strip_bound_prefix<'a>(path: &'a Path, base: &Path) -> io::Result<&'a Path> {
    path.strip_prefix(base).map_err(|_| changed_name())
}

pub(super) fn normalized_name(file: &File, volume_format: u32) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 512];
    // A held directory chain does not make a file's name immutable. At
    // most one retry allows for a conventional long path, not racing names.
    for _ in 0..2 {
        // SAFETY: the opened local handle and bounded output buffer are live.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                FILE_NAME_NORMALIZED | volume_format,
            )
        } as usize;
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        if length < buffer.len() {
            return Ok(PathBuf::from(OsString::from_wide(&buffer[..length])));
        }
        if length > MAX_PATH_BUFFER {
            break;
        }
        buffer.resize(length, 0);
    }
    Err(changed_name())
}

fn changed_name() -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        "opened NTFS name could not be matched to its bound parent and root",
    )
}
