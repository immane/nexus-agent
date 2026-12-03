use std::fs::{File, OpenOptions};
use std::io;
#[cfg(test)]
use std::io::{Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
};

#[cfg(test)]
pub(super) fn stage_request(path: &Path, expected: &[u8]) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(expected)?;
    // With ancestors held by the caller, compare under the read-sharing
    // lock to cover the create-to-reopen gap before the named handoff.
    let file = hold_regular_file(path)?;
    let mut bytes = Vec::new();
    (&file)
        .take(expected.len() as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes != expected {
        return Err(io::Error::other("MXC request changed before probing"));
    }
    Ok(file)
}

pub(super) fn hold_regular_file(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other("MXC input is not a regular file"));
    }
    Ok(file)
}
