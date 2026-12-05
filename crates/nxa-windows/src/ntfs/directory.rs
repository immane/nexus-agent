use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::mem::{offset_of, size_of_val};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Wdk::Storage::FileSystem::{
    FILE_DIRECTORY_INFORMATION, FileDirectoryInformation, NtQueryDirectoryFile,
};
use windows_sys::Win32::Foundation::{STATUS_NO_MORE_FILES, STATUS_NO_SUCH_FILE};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

use super::{
    BoundRoot, FileIdentity, check_status, file_identity, names, open_directory, split_child,
};

const PAGE_WORDS: usize = 2048;

#[derive(Debug, PartialEq, Eq)]
pub struct DirectoryEntry {
    pub name: OsString,
    pub is_dir: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DirectoryListing {
    pub entries: Vec<DirectoryEntry>,
    /// Raw entries counted against the caller's scan budget (dot entries are
    /// excluded), including entries filtered from `entries`.
    pub scanned: usize,
    /// One more entry was observed after the scan budget was consumed, even
    /// if that entry itself would not be returned by the filters.
    pub truncated: bool,
}

impl BoundRoot {
    /// List the root (`""`) or a bound relative directory, without following
    /// reparse points. `scan_limit` counts raw entries except dot entries,
    /// including entries filtered from the returned names. The caller owns
    /// the budget; any limit of at least one is accepted.
    ///
    /// The result is not a snapshot. Callers still filter protected locations
    /// and revalidate names and objects before using them.
    pub fn list_directory(&self, path: &Path, scan_limit: usize) -> io::Result<DirectoryListing> {
        check_limit(scan_limit)?;
        self.open_directory(path)?.list(scan_limit)
    }

    /// Bind a directory for listing. Its actual name can be checked before
    /// scanning and after scanning through the same bound object.
    pub fn open_directory(&self, path: &Path) -> io::Result<OpenedDirectory<'_>> {
        let wide: Vec<_> = path.as_os_str().encode_wide().collect();
        let (leaf, ancestors) = if wide.is_empty() {
            (None, Vec::new())
        } else {
            let (name, parents) = split_child(&wide)?;
            (Some(name), self.open_parents(&parents)?)
        };
        let (parent, name, scope) = if let Some(name) = leaf {
            (self.parent(&ancestors), name, "child")
        } else {
            let [.., parent, _] = self.directories.as_ref() else {
                unreachable!("the bound root retains its parent");
            };
            (parent, self.root_name.as_ref(), "root")
        };
        // Request listing access on a fresh open relative to the retained
        // parent. Ancestors need traverse only and do not share the cursor.
        let directory = open_directory(parent, name, true).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("open bound NTFS {scope} directory for listing: {error}"),
            )
        })?;
        let identity = file_identity(&directory)?;
        if leaf.is_none() && identity != self.identity {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "NTFS root name changed before directory listing",
            ));
        }
        Ok(OpenedDirectory {
            directory,
            identity,
            ancestors,
            root: self,
            is_root: leaf.is_none(),
        })
    }
}

/// A listing handle with a private cursor and the complete bound ancestry.
pub struct OpenedDirectory<'a> {
    directory: File,
    identity: FileIdentity,
    ancestors: Vec<File>,
    root: &'a BoundRoot,
    is_root: bool,
}

impl OpenedDirectory<'_> {
    pub fn identity(&self) -> FileIdentity {
        self.identity
    }

    /// Normalized name relative to the root (an empty path for the root).
    pub fn actual_path(&self) -> io::Result<PathBuf> {
        if self.is_root {
            return Ok(PathBuf::new());
        }
        names::actual_child_path(
            self.root.parent(&[]),
            self.root.parent(&self.ancestors),
            &self.directory,
        )
    }

    /// Inspect one immediate child through this listing handle.
    pub fn inspect_entry(&self, name: &OsStr) -> io::Result<Option<(FileIdentity, PathBuf)>> {
        let wide: Vec<_> = name.encode_wide().collect();
        let (leaf, parents) = split_child(&wide)?;
        if !parents.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected one NTFS entry name",
            ));
        }
        names::inspect_child(self.root.parent(&[]), &self.directory, leaf)
    }

    /// Starts the bounded scan over on this handle.
    pub fn list(&mut self, scan_limit: usize) -> io::Result<DirectoryListing> {
        check_limit(scan_limit)?;
        scan(&self.directory, scan_limit).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("enumerate bound NTFS directory: {error}"),
            )
        })
    }
}

pub(super) fn check_limit(scan_limit: usize) -> io::Result<()> {
    if scan_limit == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "NTFS directory scan limit must be at least 1",
        ));
    }
    Ok(())
}

pub(super) fn scan(directory: &File, limit: usize) -> io::Result<DirectoryListing> {
    let mut listing = DirectoryListing {
        entries: Vec::new(),
        scanned: 0,
        truncated: false,
    };
    let mut scanned = 0;
    let mut restart = true;
    // Native directory records require eight-byte buffer alignment.
    let mut page = [0u64; PAGE_WORDS];
    loop {
        let mut result = IO_STATUS_BLOCK::default();
        // SAFETY: the handle is synchronous; the aligned output and status
        // buffers stay alive for the call. No filename filter or APC is used.
        let status = unsafe {
            NtQueryDirectoryFile(
                directory.as_raw_handle(),
                null_mut(),
                None,
                null(),
                &mut result,
                page.as_mut_ptr().cast(),
                size_of_val(&page) as u32,
                FileDirectoryInformation,
                false,
                null(),
                restart,
            )
        };
        if status == STATUS_NO_MORE_FILES || (restart && status == STATUS_NO_SUCH_FILE) {
            return Ok(listing);
        }
        check_status(status)?;
        restart = false;
        let used = result.Information;
        if used == 0 || used > size_of_val(&page) {
            return Err(invalid_page());
        }
        // SAFETY: `used` is within the fully initialized page buffer.
        let mut records = unsafe { std::slice::from_raw_parts(page.as_ptr().cast::<u8>(), used) };
        while !records.is_empty() {
            let record = parse_record(records)?;
            records = record.remaining;
            if matches!(record.name.as_slice(), [46] | [46, 46]) {
                continue;
            }
            if scanned == limit {
                listing.truncated = true;
                return Ok(listing);
            }
            scanned += 1;
            listing.scanned = scanned;
            if record.attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
                && crate::path::valid_component(&record.name)
                && !crate::path::is_staging_name(&record.name)
            {
                listing.entries.push(DirectoryEntry {
                    name: OsString::from_wide(&record.name),
                    is_dir: record.attributes & FILE_ATTRIBUTE_DIRECTORY != 0,
                });
            }
        }
    }
}

struct Record<'a> {
    remaining: &'a [u8],
    attributes: u32,
    name: Vec<u16>,
}

fn parse_record(page: &[u8]) -> io::Result<Record<'_>> {
    const NAME: usize = offset_of!(FILE_DIRECTORY_INFORMATION, FileName);
    const NEXT: usize = offset_of!(FILE_DIRECTORY_INFORMATION, NextEntryOffset);
    const ATTRIBUTES: usize = offset_of!(FILE_DIRECTORY_INFORMATION, FileAttributes);
    const NAME_BYTES: usize = offset_of!(FILE_DIRECTORY_INFORMATION, FileNameLength);

    if page.len() < NAME {
        return Err(invalid_page());
    }
    let word = |offset| u32::from_le_bytes(page[offset..offset + 4].try_into().unwrap());
    let next = word(NEXT) as usize;
    let bytes = word(NAME_BYTES) as usize;
    let extent = if next == 0 { page.len() } else { next };
    if bytes == 0
        || !bytes.is_multiple_of(2)
        || bytes > crate::path::MAX_COMPONENT_UNITS * 2
        || extent < NAME + bytes
        || (next != 0 && (!next.is_multiple_of(8) || next >= page.len()))
    {
        return Err(invalid_page());
    }
    Ok(Record {
        remaining: &page[extent..],
        attributes: word(ATTRIBUTES),
        name: page[NAME..NAME + bytes]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect(),
    })
}

fn invalid_page() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid or incomplete NTFS directory page",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(next: u32, bytes: u32) -> Vec<u8> {
        let field = offset_of!(FILE_DIRECTORY_INFORMATION, FileNameLength);
        let name = offset_of!(FILE_DIRECTORY_INFORMATION, FileName);
        let mut record = vec![0; (name + 2).next_multiple_of(8)];
        record[..4].copy_from_slice(&next.to_le_bytes());
        record[field..field + 4].copy_from_slice(&bytes.to_le_bytes());
        record[name..name + 2].copy_from_slice(&65u16.to_le_bytes());
        record
    }

    #[test]
    fn directory_page_decodes_multiple_records_and_end() {
        let stride = record(0, 2).len();
        let mut page = record(stride as u32, 2);
        page.extend(record(0, 2));
        let first = parse_record(&page).unwrap();
        assert_eq!(first.name, [65]);
        assert_eq!(first.remaining.len(), stride);
        let last = parse_record(first.remaining).unwrap();
        assert_eq!(last.name, [65]);
        assert!(last.remaining.is_empty());
    }

    #[test]
    fn directory_page_rejects_partial_or_nonadvancing_records() {
        for page in [
            vec![],
            record(8, 2),
            record(0, 3),
            record(0, 100),
            record(80, 2),
        ] {
            assert!(parse_record(&page).is_err());
        }
    }
}
