//! Windows application-data placement, independent of frontend composition.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath};
use windows_sys::core::GUID;

use crate::ntfs::{BoundRoot, PrivateDirectory, PrivateLease};
use crate::path::MAX_PATH_UNITS;

const APP_ROOT: &str = "nxa";

/// Private per-user state outside the selected project's directory tree.
pub struct AppData {
    root: PrivateDirectory,
}

/// Fixed host-owned areas. No project or model string chooses their names.
#[derive(Clone, Copy)]
pub enum AppDataArea {
    Config,
    Sessions,
    Logs,
    WebView,
    #[cfg(feature = "mxc-internal")]
    MxcRequests,
    #[cfg(feature = "mxc-component")]
    MxcRuntime,
}

impl AppDataArea {
    fn name(self) -> &'static str {
        match self {
            Self::Config => "config",
            Self::Sessions => "sessions",
            Self::Logs => "logs",
            Self::WebView => "webview",
            #[cfg(feature = "mxc-internal")]
            Self::MxcRequests => "mxc",
            #[cfg(feature = "mxc-component")]
            Self::MxcRuntime => "mxc-runtime-1.1.0",
        }
    }
}

impl AppData {
    /// Bind or create `nxa` under the current user's Local AppData known
    /// folder. No fallback to the workspace or a temporary directory.
    ///
    /// Call again when selecting another project. A project must not contain
    /// the app-data root or be located inside it.
    pub fn open_for_project(project: &Path) -> io::Result<Self> {
        Self::open_at(&known_local_app_data()?, project)
    }

    pub(crate) fn open_at(local_app_data: &Path, project: &Path) -> io::Result<Self> {
        let project = BoundRoot::open(project)?;
        let base = BoundRoot::open(local_app_data)?;
        Self::bind(&base, &project)
    }

    fn bind(base: &BoundRoot, project: &BoundRoot) -> io::Result<Self> {
        if overlaps(base, project)? {
            return Err(project_overlap());
        }
        let root = PrivateDirectory::open_under(base, OsStr::new(APP_ROOT))?;
        if project.has_ancestor(root.identity()?)? {
            return Err(project_overlap());
        }
        Ok(Self { root })
    }

    /// Open a single area lazily through the already bound private root.
    /// Each area has its own writer guard. This does not configure a logger
    /// or a WebView engine, or authorize those libraries to write directly.
    pub fn open_area(&self, area: AppDataArea) -> io::Result<PrivateDirectory> {
        self.root.open_child(OsStr::new(area.name()))
    }

    /// Bind a private profile for the native desktop. Retain the returned
    /// directory for the lifetime of the named WebView2 handoff.
    pub fn open_webview_profile(&self) -> io::Result<(PrivateDirectory, PathBuf)> {
        let directory = self.open_area(AppDataArea::WebView)?;
        let path = directory.dos_path()?;
        Ok((directory, path))
    }

    /// Open a workspace-specific, exclusive history store. The reserved
    /// `default` project designation must never bind another checkout's
    /// saved conversation to this workspace's tools.
    pub fn open_project_sessions(project: &Path) -> io::Result<(PrivateDirectory, PrivateLease)> {
        Self::open_project_sessions_at(&known_local_app_data()?, project)
    }

    fn open_project_sessions_at(
        local_app_data: &Path,
        project: &Path,
    ) -> io::Result<(PrivateDirectory, PrivateLease)> {
        let project = BoundRoot::open(project)?;
        let base = BoundRoot::open(local_app_data)?;
        let app = Self::bind(&base, &project)?;
        let directory = app
            .open_area(AppDataArea::Sessions)?
            .open_child(OsStr::new(&project.storage_key()?))?;
        let owner = directory.open_child(OsStr::new("owner"))?.lease()?;
        Ok((directory, owner))
    }
}

/// Check whether the bound checkout can contain or reside in private
/// application data. An error means the check could not be completed.
/// Unlike opening the store, this never creates anything.
pub fn project_overlaps_private_data(project: &BoundRoot) -> io::Result<bool> {
    let base = BoundRoot::open(&known_local_app_data()?)?;
    overlaps(&base, project)
}

fn overlaps(base: &BoundRoot, project: &BoundRoot) -> io::Result<bool> {
    if base.has_ancestor(project.identity())? {
        return Ok(true);
    }
    // The held project ancestor chain prevents replacing an existing parent
    // between inspection and binding.
    match base.inspect_entry(Path::new(APP_ROOT))? {
        Some((id, _)) => project.has_ancestor(id),
        None => Ok(false),
    }
}

fn project_overlap() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Windows application data and project directories overlap",
    )
}

struct KnownFolderPath(*mut u16);

impl Drop for KnownFolderPath {
    fn drop(&mut self) {
        // SAFETY: the Shell API documents CoTaskMemFree for its result
        // including failure; CoTaskMemFree accepts null.
        unsafe { CoTaskMemFree(self.0.cast()) };
    }
}

pub(crate) fn known_local_app_data() -> io::Result<PathBuf> {
    known_folder(&FOLDERID_LocalAppData)
}

pub(crate) fn known_folder(folder: &GUID) -> io::Result<PathBuf> {
    let mut result = KnownFolderPath(null_mut());
    // SAFETY: the GUID and output slot are valid. Flags zero request
    // verification without creation, and a null token means current user.
    let status = unsafe { SHGetKnownFolderPath(folder, 0, null_mut(), &mut result.0) };
    if status < 0 {
        return Err(io::Error::other(format!(
            "Windows Known Folder lookup failed (HRESULT 0x{:08x})",
            status as u32,
        )));
    }
    if !result.0.is_null() {
        for length in 0..=MAX_PATH_UNITS {
            // SAFETY: success returns a terminated UTF-16 allocation; never
            // read past its first NUL or our local path size limit.
            if unsafe { *result.0.add(length) } == 0 {
                if length > 0 {
                    // SAFETY: the scan just established this initialized range.
                    let units = unsafe { std::slice::from_raw_parts(result.0, length) };
                    return Ok(OsString::from_wide(units).into());
                }
                break;
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "Windows Known Folder path is invalid",
    ))
}

#[cfg(test)]
mod tests;
