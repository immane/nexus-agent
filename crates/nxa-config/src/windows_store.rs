//! Host-managed Windows provider/model configuration. Credentials remain
//! references in the document; secret-file persistence is not enabled.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use nxa_windows::app_data::{AppData, AppDataArea};
use nxa_windows::ntfs::PrivateDirectory;

use super::{
    CONFIG_FILE_NAME, ConfigError, ConfigErrorKind, MAX_DOCUMENT_BYTES, UserConfig, invalid,
};

/// The provider/model document under the private Windows configuration area.
/// Opening this store does not load settings, resolve credentials, or apply
/// project configuration. The frontend must bind it for the selected project.
pub struct WindowsConfigStore {
    directory: PrivateDirectory,
}

impl WindowsConfigStore {
    /// Bind the managed store outside the selected project, without a
    /// path-based fallback if Local AppData or the private ACL is unavailable.
    pub fn open_for_project(project: &Path) -> Result<Self, ConfigError> {
        let app = AppData::open_for_project(project)
            .map_err(|_| store_error("private Windows configuration location is unavailable"))?;
        let directory = app
            .open_area(AppDataArea::Config)
            .map_err(|_| store_error("private Windows configuration directory is unavailable"))?;
        Ok(Self { directory })
    }

    /// Read the existing strict provider/model JSON. Only a missing file
    /// yields `None`; unsafe files and invalid documents return errors.
    pub fn load(&self) -> Result<Option<UserConfig>, ConfigError> {
        let bytes = self
            .directory
            .read(OsStr::new(CONFIG_FILE_NAME), MAX_DOCUMENT_BYTES)
            .map_err(|error| match error.kind() {
                io::ErrorKind::InvalidData => invalid("configuration is too large"),
                _ => store_error("private Windows configuration could not be read"),
            })?;
        bytes
            .map(|bytes| {
                let text =
                    std::str::from_utf8(&bytes).map_err(|_| invalid("configuration is invalid"))?;
                UserConfig::from_json(text)
            })
            .transpose()
    }

    /// Save the initial document with the existing JSON format. This never
    /// replaces an existing file, even if its bytes are identical.
    pub fn initialize(&self, config: &UserConfig) -> Result<(), ConfigError> {
        let text = config.to_json();
        if text.len() > MAX_DOCUMENT_BYTES {
            return Err(invalid("configuration is too large"));
        }
        let mut writer = self
            .directory
            .try_writer()
            .map_err(|error| match error.kind() {
                io::ErrorKind::WouldBlock => {
                    store_error("private Windows configuration writer is busy")
                }
                _ => store_error("private Windows configuration writer is unavailable"),
            })?;
        writer
            .create_new(OsStr::new(CONFIG_FILE_NAME), text.as_bytes())
            .map_err(|error| match error.kind() {
                io::ErrorKind::AlreadyExists => store_error("Windows configuration already exists"),
                _ => store_error("private Windows configuration could not be written"),
            })
    }
}

fn store_error(message: &'static str) -> ConfigError {
    ConfigError {
        kind: ConfigErrorKind::Io,
        message,
    }
}

#[cfg(test)]
#[path = "windows_store/tests.rs"]
mod tests;
