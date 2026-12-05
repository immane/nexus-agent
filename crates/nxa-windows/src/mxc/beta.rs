//! Host-bound command prerequisites for the Windows-only MXC Beta.

use std::ffi::OsString;
use std::io;
use std::num::NonZeroU32;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

use windows_sys::Win32::System::SystemInformation::{
    GetSystemDirectoryW, GetSystemWindowsDirectoryW,
};
use windows_sys::Win32::UI::Shell::FOLDERID_Profile;

use crate::app_data::{known_folder, known_local_app_data};
use crate::ntfs::BoundRoot;

use super::component::InstalledComponent;
use super::launcher::run_with_private_root;
use super::{
    InternalFailure, InternalOutput, InternalProtection, InternalStaging, NetworkPolicy,
    ProcessRequest, encode_command_line,
};

/// Host-approved checkout and the one OS-supplied command entry point.
/// This grants no authority; a caller must dispatch only a Runtime-authorized
/// call with a live deadline and cancellation token.
pub struct BetaCommand {
    installed: InstalledComponent,
    staging: InternalStaging,
    protection: InternalProtection,
    checkout: String,
    system: String,
    local_app_data: String,
    program: String,
    program_dir: String,
}

impl BetaCommand {
    /// Bind the real checkout and system paths before fetching anything.
    /// The app's own directory and the Windows hierarchy cannot be a checkout.
    pub fn open(
        checkout: &Path,
        checkout_protected: &[&'static str],
        profile_protected: &[&'static str],
    ) -> io::Result<Self> {
        let root = BoundRoot::open(checkout)?;
        let system = BoundRoot::open(&system_path(false)?)?;
        let bin = BoundRoot::open(&system_path(true)?)?;
        let image = std::env::current_exe()?;
        let app = BoundRoot::open(image.parent().ok_or_else(refused)?)?;
        for protected in [&system, &bin, &app] {
            if root.has_ancestor(protected.identity())?
                || protected.has_ancestor(root.identity())?
            {
                return Err(refused());
            }
        }
        if !bin.has_ancestor(system.identity())? {
            return Err(refused());
        }
        let profile = BoundRoot::open(&known_folder(&FOLDERID_Profile)?)?;
        let local_app_data = BoundRoot::open(&known_local_app_data()?)?;
        if profile.has_ancestor(root.identity())?
            || root.has_ancestor(local_app_data.identity())?
            || local_app_data.has_ancestor(root.identity())?
        {
            return Err(refused());
        }
        let program_dir = BoundRoot::open(&bin.dos_path()?.join(r"WindowsPowerShell\v1.0"))?;
        let program_dir_path = program_dir.dos_path()?;
        let program_file = program_dir_path.join("powershell.exe");
        // Trusted OS images may be hard-linked by Windows servicing. Only
        // allow the fixed system image, and never follow a reparse point.
        let _image = program_dir.open_file(Path::new("powershell.exe"))?;
        let program = text(program_file)?;
        encode_command_line(&program, &[])?;
        let checkout = root.dos_path()?;
        let protection = InternalProtection::bind(
            &checkout,
            &profile.dos_path()?,
            checkout_protected,
            profile_protected,
        )?;
        let staging = InternalStaging::open(&checkout)?;
        let installed = InstalledComponent::open_release(&checkout)?;
        Ok(Self {
            installed,
            staging,
            protection,
            checkout: text(checkout)?,
            system: text(system.dos_path()?)?,
            local_app_data: text(local_app_data.dos_path()?)?,
            program,
            program_dir: text(program_dir_path)?,
        })
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn run(
        &self,
        arguments: &[&str],
        network: NetworkPolicy,
        capture_limit: usize,
        deadline: Instant,
        cancelled: impl Fn() -> bool,
    ) -> Result<InternalOutput, InternalFailure> {
        if cancelled() {
            return Err(InternalFailure::CancelledBeforeLaunch);
        }
        if Instant::now() >= deadline {
            return Err(InternalFailure::DeadlineBeforeLaunch);
        }
        let executor = self
            .installed
            .executor_path()
            .map_err(|_| InternalFailure::Refused)?;
        let private_root = self
            .staging
            .private_root()
            .map_err(|_| InternalFailure::Refused)?;
        let request = ProcessRequest {
            executable: &self.program,
            arguments,
            checkout: &self.checkout,
            system_root: &self.system,
            local_app_data: &self.local_app_data,
            read_only_paths: &[&self.program_dir],
            denied_paths: &[],
            network,
            timeout_ms: NonZeroU32::new(60_000).expect("static timeout"),
        };
        run_with_private_root(
            &executor,
            &self.staging,
            &self.protection,
            &request,
            Some(&private_root),
            capture_limit,
            deadline,
            cancelled,
        )
    }
}

fn system_path(binary_directory: bool) -> io::Result<PathBuf> {
    let mut path = [0u16; 260];
    // SAFETY: the APIs receive the exact writable buffer size in UTF-16
    // units and keep no pointer after the synchronous call.
    let length = unsafe {
        if binary_directory {
            GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32)
        } else {
            GetSystemWindowsDirectoryW(path.as_mut_ptr(), path.len() as u32)
        }
    } as usize;
    if length == 0 || length >= path.len() {
        return Err(refused());
    }
    Ok(OsString::from_wide(&path[..length]).into())
}

fn text(path: PathBuf) -> io::Result<String> {
    path.into_os_string().into_string().map_err(|_| refused())
}

fn refused() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Windows Beta command prerequisites could not be bound",
    )
}
