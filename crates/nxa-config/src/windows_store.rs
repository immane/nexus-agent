//! Host-managed Windows provider/model configuration. Credentials remain
//! references in the provider document; managed saves commit it together
//! with the separate credential map in a private snapshot.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use nxa_windows::app_data::{AppData, AppDataArea};
use nxa_windows::ntfs::{PrivateDirectory, PrivateWriter};
use serde_json::{Map, Value, json};

use super::{
    CONFIG_FILE_NAME, ConfigError, ConfigErrorKind, MAX_CREDENTIAL_BYTES, MAX_DOCUMENT_BYTES,
    UserConfig, invalid, missing_credential,
};
use crate::CredentialRef;

// Short literal names need no automatic NTFS alias. Each update creates a
// new name without replacement, then retires the old object by handle.
const SLOTS: [&str; 2] = ["PROV0.NXA", "PROV1.NXA"];
const STAGING: &str = "PROVNEXT.NXA";
const MAX_SNAPSHOT_BYTES: usize = 2 * MAX_DOCUMENT_BYTES + 128;

struct Snapshot {
    slot: usize,
    generation: u64,
    bytes: Vec<u8>,
    config: UserConfig,
    credentials: Map<String, Value>,
}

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

    /// Load the latest managed settings, or the initial provider document
    /// when no managed save has been made. Recover an interrupted retirement
    /// before exposing settings or resolving any stored credential.
    pub fn load(&self) -> Result<Option<UserConfig>, ConfigError> {
        let writer = self.writer()?;
        match self.snapshot(&writer)? {
            Some(snapshot) => Ok(Some(snapshot.config)),
            None => self.load_initial(),
        }
    }

    fn load_initial(&self) -> Result<Option<UserConfig>, ConfigError> {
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
        let text = config_document(config)?;
        let mut writer = self.writer()?;
        if self.snapshot(&writer)?.is_some() {
            return Err(store_error("Windows configuration already exists"));
        }
        writer
            .create_new(OsStr::new(CONFIG_FILE_NAME), text.as_bytes())
            .map_err(|error| match error.kind() {
                io::ErrorKind::AlreadyExists => store_error("Windows configuration already exists"),
                _ => store_error("private Windows configuration could not be written"),
            })
    }

    /// Commit an authenticated settings edit with an optional new key. A
    /// profile and its key are published together; orphaned keys are removed.
    /// An external explicit config is not a managed store.
    pub fn update(
        &self,
        expected: &UserConfig,
        config: &UserConfig,
        key: Option<(&str, &str)>,
    ) -> Result<(), ConfigError> {
        let writer = self.writer()?;
        let mut old = self.snapshot(&writer)?;
        let initial;
        let current = match &old {
            Some(snapshot) => &snapshot.config,
            None => {
                initial = self
                    .load_initial()?
                    .unwrap_or_else(UserConfig::default_config);
                &initial
            }
        };
        if current != expected {
            return Err(stale_config());
        }
        if key.is_none() && current == config {
            return Ok(());
        }
        let mut credentials = old
            .as_mut()
            .map_or_else(Map::new, |old| std::mem::take(&mut old.credentials));
        if let Some((id, value)) = key {
            if !config.provider(id).is_some_and(|profile| {
                matches!(&profile.credential, CredentialRef::Stored { provider } if provider == id)
            }) || !valid_key(id, value)
            {
                return Err(invalid("credential value is invalid"));
            }
            credentials.insert(id.to_owned(), Value::String(value.to_owned()));
        }
        credentials.retain(|id, _| {
            config.providers().iter().any(|profile| {
                matches!(&profile.credential, CredentialRef::Stored { provider } if provider == id)
            })
        });
        let (slot, generation) = match &old {
            Some(old) => (
                1 - old.slot,
                old.generation
                    .checked_add(1)
                    .ok_or_else(|| store_error("Windows configuration generation exhausted"))?,
            ),
            None => (0, 1),
        };
        let bytes = snapshot_bytes(generation, config, &credentials)?;
        let retire = old
            .as_ref()
            .map(|old| writer.prepare_retirement(OsStr::new(SLOTS[old.slot]), &old.bytes))
            .transpose()
            .map_err(|_| store_error("private Windows configuration cannot be retired"))?;
        writer
            .create_new_with_staging(OsStr::new(SLOTS[slot]), &bytes, OsStr::new(STAGING))
            .map_err(|_| store_error("private Windows configuration could not be published"))?;
        if let Some(retire) = retire {
            retire.retire().map_err(|_| recovery_required())?;
        }
        Ok(())
    }

    /// Resolve only against the same provider configuration the caller is
    /// using. An external writer cannot pair an old endpoint with a new key.
    pub fn resolve_stored(&self, expected: &UserConfig, id: &str) -> Result<String, ConfigError> {
        let writer = self.writer()?;
        let snapshot = self.snapshot(&writer)?.ok_or_else(missing_credential)?;
        if expected != &snapshot.config {
            return Err(stale_config());
        }
        snapshot
            .credentials
            .get(id)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(missing_credential)
    }

    fn writer(&self) -> Result<PrivateWriter<'_>, ConfigError> {
        self.directory
            .try_writer()
            .map_err(|error| match error.kind() {
                io::ErrorKind::WouldBlock => {
                    store_error("private Windows configuration writer is busy")
                }
                _ => store_error("private Windows configuration writer is unavailable"),
            })
    }

    fn snapshot(&self, writer: &PrivateWriter<'_>) -> Result<Option<Snapshot>, ConfigError> {
        let staging = OsStr::new(STAGING);
        if let Some(bytes) = self
            .directory
            .read(staging, MAX_SNAPSHOT_BYTES)
            .map_err(|_| recovery_required())?
        {
            // A stage is never a commit, even if it contains a full snapshot.
            writer
                .prepare_retirement(staging, &bytes)
                .and_then(|retire| retire.retire())
                .map_err(|_| recovery_required())?;
        }
        let read = |slot: usize| {
            self.directory
                .read(OsStr::new(SLOTS[slot]), MAX_SNAPSHOT_BYTES)
                .map_err(|_| store_error("private Windows configuration could not be read"))?
                .map(|bytes| parse_snapshot(slot, bytes))
                .transpose()
        };
        match (read(0)?, read(1)?) {
            (None, only) | (only, None) => Ok(only),
            (Some(a), Some(b)) => {
                let (old, new) = if a.generation < b.generation {
                    (a, b)
                } else {
                    (b, a)
                };
                if old.generation.checked_add(1) != Some(new.generation) {
                    return Err(invalid(
                        "private Windows configuration generations are invalid",
                    ));
                }
                writer
                    .prepare_retirement(OsStr::new(SLOTS[old.slot]), &old.bytes)
                    .and_then(|retire| retire.retire())
                    .map_err(|_| recovery_required())?;
                Ok(Some(new))
            }
        }
    }
}

fn valid_key(id: &str, value: &str) -> bool {
    crate::model::is_id_text(id)
        && !value.is_empty()
        && value.len() <= MAX_CREDENTIAL_BYTES
        && !value.bytes().any(|byte| byte.is_ascii_control())
}

fn config_document(config: &UserConfig) -> Result<String, ConfigError> {
    let text = config.to_json();
    if text.len() > MAX_DOCUMENT_BYTES {
        return Err(invalid("configuration is too large"));
    }
    Ok(text)
}

fn snapshot_bytes(
    generation: u64,
    config: &UserConfig,
    credentials: &Map<String, Value>,
) -> Result<Vec<u8>, ConfigError> {
    let document = config_document(config)?;
    let config = crate::store::parse_document(&document)?;
    if serde_json::to_string(credentials)
        .map_err(|_| invalid("credentials are invalid"))?
        .len()
        > MAX_DOCUMENT_BYTES
    {
        return Err(invalid("credentials are too large"));
    }
    Ok(
        json!({ "generation": generation, "config": config, "credentials": credentials })
            .to_string()
            .into_bytes(),
    )
}

fn parse_snapshot(slot: usize, bytes: Vec<u8>) -> Result<Snapshot, ConfigError> {
    let invalid_snapshot = || invalid("private Windows configuration is invalid");
    let text = std::str::from_utf8(&bytes).map_err(|_| invalid_snapshot())?;
    let mut document = nxa_validation::parse_document_object(text, MAX_SNAPSHOT_BYTES)
        .map_err(|_| invalid_snapshot())?;
    let object = document.as_object_mut().ok_or_else(invalid_snapshot)?;
    let generation = object
        .remove("generation")
        .and_then(|value| value.as_u64())
        .filter(|generation| *generation != 0 && (*generation - 1) % 2 == slot as u64)
        .ok_or_else(invalid_snapshot)?;
    let config = UserConfig::from_json(
        &object
            .remove("config")
            .ok_or_else(invalid_snapshot)?
            .to_string(),
    )?;
    let credentials = match object.remove("credentials") {
        Some(Value::Object(map)) if object.is_empty() => map,
        _ => return Err(invalid_snapshot()),
    };
    if !credentials
        .iter()
        .all(|(id, value)| value.as_str().is_some_and(|key| valid_key(id, key)))
        || serde_json::to_string(&credentials)
            .map_err(|_| invalid_snapshot())?
            .len()
            > MAX_DOCUMENT_BYTES
    {
        return Err(invalid_snapshot());
    }
    Ok(Snapshot {
        slot,
        generation,
        bytes,
        config,
        credentials,
    })
}

fn stale_config() -> ConfigError {
    store_error("Windows configuration changed in another instance; restart nxa")
}

fn recovery_required() -> ConfigError {
    store_error("Windows configuration save could not be confirmed; restart nxa")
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
