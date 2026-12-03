use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::{
    FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW, VOLUME_NAME_NONE,
};

use super::{file_identity, open_regular_file, split_child};

const MAX_PATH_BUFFER: usize = 32_768;

pub(super) fn actual_child_path(root: &File, parent: &File, child: &File) -> io::Result<PathBuf> {
    let parent_path = normalized_name(parent)?;
    let child_path = match normalized_name(child) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(changed_name()),
        result => result?,
    };
    let leaf = strip_bound_prefix(&child_path, &parent_path)?;
    let leaf: Vec<_> = leaf.as_os_str().encode_wide().collect();
    let (_, components) = split_child(&leaf)?;
    if !components.is_empty() {
        return Err(changed_name());
    }
    let current = match open_regular_file(parent, &leaf) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(changed_name()),
        result => result?,
    };
    if file_identity(&current)? != file_identity(child)? {
        return Err(changed_name());
    }

    let root_path = if std::ptr::eq(root, parent) {
        parent_path
    } else {
        normalized_name(root)?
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

fn normalized_name(file: &File) -> io::Result<PathBuf> {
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
                FILE_NAME_NORMALIZED | VOLUME_NAME_NONE,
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
