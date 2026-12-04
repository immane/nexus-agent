//! Host-side entropy from the Windows system-preferred random generator.

use std::io;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::STATUS_SUCCESS;
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};

/// Generate 128 bits of OS entropy. No fallback on failure.
pub fn random_128() -> io::Result<[u8; 16]> {
    let mut bytes = [0; 16];
    // SAFETY: the system-preferred RNG takes a null algorithm handle and
    // the supplied writable buffer remains valid for the synchronous call.
    let status = unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != STATUS_SUCCESS {
        return Err(io::Error::other("Windows system randomness unavailable"));
    }
    Ok(bytes)
}
