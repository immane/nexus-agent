use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;

use windows_sys::Wdk::Storage::FileSystem::{
    FILE_CREATE, FILE_DELETE_ON_CLOSE, FILE_NON_DIRECTORY_FILE, FILE_OPEN,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_GENERIC_WRITE, FILE_READ_DATA, FILE_SHARE_READ, READ_CONTROL, VOLUME_NAME_DOS,
};

use super::{PrivateDirectory, SecurityDescriptor, data_component, not_private, verify_descriptor};
use crate::ntfs::{file_stamp, names, open_at, open_at_with_security};

/// The writer is also the lease: no name-based reopen by the host, and no
/// other opener may request write/delete access while it is held. Named
/// readers must share both the lease's write and delete access.
pub(crate) struct EphemeralFile<'a> {
    directory: &'a PrivateDirectory,
    leaf: Vec<u16>,
    file: File,
}

impl PrivateDirectory {
    pub(crate) fn dos_path(&self) -> io::Result<PathBuf> {
        let path = names::normalized_name(&self.directory, VOLUME_NAME_DOS)?;
        let text = path.to_str().ok_or_else(not_private)?;
        let dos = text.strip_prefix(r"\\?\").ok_or_else(not_private)?;
        let wide: Vec<_> = dos.encode_utf16().collect();
        crate::path::absolute(&wide)?;
        Ok(PathBuf::from(dos))
    }

    pub(crate) fn create_ephemeral(&self, name: &OsStr) -> io::Result<EphemeralFile<'_>> {
        let leaf = data_component(name)?;
        let security = SecurityDescriptor::current_user()?;
        verify_descriptor(&self.directory, &security)?;
        let file = open_at_with_security(
            &self.directory,
            &leaf,
            FILE_GENERIC_WRITE | DELETE,
            FILE_SHARE_READ,
            FILE_CREATE,
            FILE_NON_DIRECTORY_FILE | FILE_DELETE_ON_CLOSE,
            Some(&security),
        )?;
        Ok(EphemeralFile {
            directory: self,
            leaf,
            file,
        })
    }
}

impl EphemeralFile<'_> {
    /// Called once before sharing the file name with the trusted executor.
    pub(crate) fn write_request(&mut self, bytes: &[u8]) -> io::Result<()> {
        let security = SecurityDescriptor::current_user()?;
        verify_descriptor(&self.directory.directory, &security)?;
        verify_descriptor(&self.file, &security)?;
        let before = file_stamp(&self.file)?;
        if !before.has_single_link() || before.size != 0 {
            return Err(not_private());
        }
        self.file.write_all(bytes)?;
        self.file.sync_all()?;
        verify_descriptor(&self.file, &security)?;
        verify_descriptor(&self.directory.directory, &security)?;
        let after = file_stamp(&self.file)?;
        if !after.has_single_link() || after.size != bytes.len() as u64 {
            return Err(not_private());
        }
        Ok(())
    }

    pub(crate) fn finish(self) -> io::Result<()> {
        let Self {
            file,
            directory,
            leaf,
        } = self;
        // NTFS removes the entry on close, including on process termination.
        // Do not delete by name: if it is still present, report uncertainty.
        drop(file);
        match open_at(
            &directory.directory,
            &leaf,
            FILE_READ_DATA | READ_CONTROL,
            FILE_SHARE_READ,
            FILE_OPEN,
            FILE_NON_DIRECTORY_FILE,
        ) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err(io::Error::other(
                "private MXC request cleanup not confirmed",
            )),
        }
    }
}
