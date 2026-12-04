//! Placement and offline reuse.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::app_data::{AppData, AppDataArea};
use crate::ntfs::{PrivateDirectory, WRITER_LOCK};

use super::{MAX_ARCHIVE_BYTES, MEMBER_DIGESTS, MEMBERS, invalid, missing_members, verify_archive};

/// The versioned private installation and its bound directory chain. This
/// does not authorize execution; the launcher must still hold and verify the
/// image at launch, and the approved checkout must not overlap the store.
pub struct InstalledComponent {
    directory: PrivateDirectory,
    path: PathBuf,
}

impl InstalledComponent {
    /// Obtain the pinned nxa GitHub Release asset only if the private
    /// installation needs files. No override URL, upstream fallback, or
    /// unverified installation is admitted.
    pub fn open_release(project: &Path) -> io::Result<Self> {
        Self::open_or_install(project, super::release::download_release)
    }

    /// Reuse a complete verified installation without invoking `fetch`.
    /// Otherwise verify the complete incoming ZIP before creating missing
    /// files. Leave altered files untouched and report the installation error.
    pub fn open_or_install<R: Read>(
        project: &Path,
        fetch: impl FnOnce() -> io::Result<R>,
    ) -> io::Result<Self> {
        Self::open_in(&AppData::open_for_project(project)?, fetch)
    }

    fn open_in<R: Read>(
        app_data: &AppData,
        fetch: impl FnOnce() -> io::Result<R>,
    ) -> io::Result<Self> {
        let directory = app_data.open_area(AppDataArea::MxcRuntime)?;
        let path = directory.dos_path()?;
        let component = Self { directory, path };
        let mut writer = component.directory.try_writer()?;
        let missing = component.inspect()?;
        if missing.iter().any(|&missing| missing) {
            let mut bytes = Vec::new();
            fetch()?
                .take(MAX_ARCHIVE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)?;
            let verified = verify_archive(&bytes)?;
            // Publish the executable last. An interrupted install may
            // resume by validating the files already published, never
            // replacing them. Do not admit an incomplete installation.
            for ((name, bytes), missing) in verified.files().zip(missing) {
                if missing {
                    writer.create_new(OsStr::new(name), bytes)?;
                }
            }
            component.executor_path()?;
        }
        drop(writer);
        Ok(component)
    }

    /// Check the private layout again before handing a path to the launcher.
    /// The owner-only store is not a boundary against other same-user code.
    pub fn executor_path(&self) -> io::Result<PathBuf> {
        if self.inspect()?.iter().any(|&missing| missing) {
            return Err(invalid("incomplete private MXC component installation"));
        }
        Ok(self.path.join("wxc-exec.exe"))
    }

    fn inspect(&self) -> io::Result<[bool; MEMBERS.len()]> {
        // The owner-only directory and its parent chain are held. Count only
        // known names, including the store writer lock. The private reads
        // below enforce single links, regular files and protected DACLs.
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.as_os_str();
            if !entry.file_type()?.is_file()
                || (name != OsStr::new(WRITER_LOCK)
                    && !MEMBERS.iter().any(|(file, _)| name == OsStr::new(file)))
            {
                return Err(invalid(
                    "unexpected entry in private MXC component directory",
                ));
            }
        }
        missing_members(&MEMBER_DIGESTS, |name, limit| {
            self.directory.read(OsStr::new(name), limit)
        })
    }
}

#[cfg(test)]
mod tests;
