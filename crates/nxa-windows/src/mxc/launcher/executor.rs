use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::ptr::null;

use windows_sys::Win32::Foundation::STATUS_SUCCESS;
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

use crate::mxc::PINNED_EXECUTOR_SHA256;
use crate::ntfs::{BoundRoot, OpenedFile};

const EXECUTOR_NAME: &str = "wxc-exec.exe";
const MAX_EXECUTOR_BYTES: u64 = 32 * 1024 * 1024;
/// The verified image and its ancestors stay held through probe and launch.
/// The host still owns installation trust; the digest covers only the image.
pub(super) struct VerifiedExecutor {
    pub(super) directory: BoundRoot,
    pub(super) path: PathBuf,
    _image: OpenedFile,
}

impl VerifiedExecutor {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        let leaf = path
            .file_name()
            .filter(|leaf| is_executor_name(Path::new(leaf)));
        let leaf = leaf.ok_or_else(refused)?;
        let directory = BoundRoot::open(path.parent().ok_or_else(refused)?)?;
        let mut image = directory.hold_file_for_read(Path::new(leaf))?;
        let stamp = image.stamp()?;
        let size = stamp.size();
        let actual = image.actual_path()?;
        if !stamp.has_single_link() || !is_executor_name(&actual) || size > MAX_EXECUTOR_BYTES {
            return Err(refused());
        }
        let mut bytes = Vec::with_capacity(size as usize);
        (&mut image).take(size + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != size
            || sha256(&bytes)? != PINNED_EXECUTOR_SHA256
            || image.stamp()? != stamp
        {
            return Err(refused());
        }
        let path = directory.dos_path()?.join(actual);
        let actual_parent = BoundRoot::open(path.parent().ok_or_else(refused)?)?;
        if actual_parent.identity() != directory.identity() {
            return Err(refused());
        }
        let path_text = path.to_str().ok_or_else(refused)?;
        crate::mxc::encode_command_line(path_text, &[])?;
        Ok(Self {
            directory: actual_parent,
            path,
            _image: image,
        })
    }
}

fn is_executor_name(path: &Path) -> bool {
    path.as_os_str().eq_ignore_ascii_case(EXECUTOR_NAME)
}

fn sha256(bytes: &[u8]) -> io::Result<[u8; 32]> {
    let len = u32::try_from(bytes.len()).map_err(|_| refused())?;
    let mut digest = [0; 32];
    // SAFETY: SHA-256 takes no secret; both buffers remain live for the
    // synchronous call and their lengths describe the exact allocations.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            bytes.as_ptr(),
            len,
            digest.as_mut_ptr(),
            digest.len() as u32,
        )
    };
    if status != STATUS_SUCCESS {
        return Err(refused());
    }
    Ok(digest)
}

fn refused() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "pinned MXC executor could not be verified",
    )
}

#[cfg(test)]
mod tests;
