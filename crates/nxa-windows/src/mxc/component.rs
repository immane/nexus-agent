//! Offline verification for the separate Windows x64 MXC component.

use std::io::{self, Cursor, Read};

use sha2::{Digest, Sha256};
use zip::{CompressionMethod, ZipArchive};

use super::PINNED_EXECUTOR_SHA256;

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
mod install;
mod release;
#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub use install::InstalledComponent;

pub const ASSET_NAME: &str = "nxa-mxc-1.1.0-x86_64-pc-windows-msvc.zip";
/// Acquisition must enforce this limit while reading, not just after download.
pub const MAX_ARCHIVE_BYTES: usize = 8 * 1024 * 1024;
// Exact candidate bytes built by scripts/package-windows-mxc.py. These bytes
// must be preserved if the component is published, not rebuilt on upload.
const ARCHIVE_SHA256: [u8; 32] = [
    0xd6, 0x8b, 0x7f, 0x61, 0x2d, 0x9c, 0x73, 0xda, 0x85, 0xa4, 0x2f, 0x91, 0xa2, 0x03, 0x21, 0xd4,
    0xc3, 0xc3, 0x49, 0x9c, 0x72, 0xcd, 0xc7, 0x41, 0x62, 0xbe, 0x44, 0xd5, 0xbf, 0xcf, 0xc2, 0x28,
];

const MEMBERS: [(&str, usize); 3] = [
    ("LICENSE.md", 16 * 1024),
    ("manifest.json", 16 * 1024),
    ("wxc-exec.exe", 32 * 1024 * 1024),
];

#[cfg(any(
    test,
    all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")
))]
const MEMBER_DIGESTS: [[u8; 32]; MEMBERS.len()] = [
    [
        0xd9, 0xa1, 0xb1, 0xe3, 0x0d, 0x63, 0x3d, 0x57, 0x32, 0xea, 0x18, 0xe3, 0xcb, 0xa9, 0x53,
        0x8d, 0x29, 0x3e, 0xbc, 0x53, 0xe1, 0xa9, 0xe4, 0xe9, 0x6a, 0xb7, 0x39, 0xe0, 0xc5, 0xc4,
        0xf1, 0xcb,
    ],
    [
        0xac, 0xe7, 0x86, 0xfa, 0x7b, 0x13, 0xef, 0x21, 0xdd, 0x57, 0xf8, 0xf6, 0x84, 0x56, 0xda,
        0xd5, 0xf7, 0x9c, 0xaf, 0x94, 0xe0, 0xfb, 0xac, 0xa4, 0x71, 0x42, 0x79, 0x3a, 0xca, 0x95,
        0x61, 0x31,
    ],
    PINNED_EXECUTOR_SHA256,
];

#[cfg(any(
    test,
    all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")
))]
fn missing_members(
    digests: &[[u8; 32]; MEMBERS.len()],
    read: impl Fn(&str, usize) -> io::Result<Option<Vec<u8>>>,
) -> io::Result<[bool; MEMBERS.len()]> {
    let mut missing = [false; MEMBERS.len()];
    for (i, &(name, limit)) in MEMBERS.iter().enumerate() {
        match read(name, limit)? {
            Some(bytes) if hash(&bytes) == digests[i] => {}
            Some(_) => return Err(invalid("installed MXC component digest mismatch")),
            None => missing[i] = true,
        }
    }
    Ok(missing)
}

/// A verified inventory with fixed install names, never archive-supplied paths.
pub struct VerifiedComponent([Vec<u8>; MEMBERS.len()]);

impl VerifiedComponent {
    pub fn files(&self) -> impl Iterator<Item = (&'static str, &[u8])> {
        MEMBERS
            .iter()
            .zip(&self.0)
            .map(|((name, _), bytes)| (*name, bytes.as_slice()))
    }
}

/// Check the exact candidate ZIP before parsing it. This does not download
/// or install the component and never executes any of its contents.
pub fn verify_archive(bytes: &[u8]) -> io::Result<VerifiedComponent> {
    verify(bytes, ARCHIVE_SHA256, PINNED_EXECUTOR_SHA256)
}

fn verify(
    bytes: &[u8],
    archive_digest: [u8; 32],
    executor_digest: [u8; 32],
) -> io::Result<VerifiedComponent> {
    if bytes.len() > MAX_ARCHIVE_BYTES || hash(bytes) != archive_digest {
        return Err(invalid("MXC component archive digest or size mismatch"));
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(io::Error::other)?;
    if archive.len() != MEMBERS.len() {
        return Err(invalid("unexpected MXC component inventory"));
    }
    archive
        .validate_header_consistency()
        .map_err(io::Error::other)?;
    let mut files = [const { Vec::new() }; MEMBERS.len()];
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(io::Error::other)?;
        let Some(slot) = MEMBERS
            .iter()
            .position(|(name, _)| entry.name_raw() == name.as_bytes())
        else {
            return Err(invalid("unexpected MXC component entry"));
        };
        let limit = MEMBERS[slot].1 as u64;
        let size = entry.size();
        if !files[slot].is_empty()
            || entry.unix_mode() != Some(0o100644)
            || entry.compression() != CompressionMethod::Deflated
            || size == 0
            || size > limit
        {
            return Err(invalid("invalid MXC component entry"));
        }
        entry.take(size + 1).read_to_end(&mut files[slot])?;
        if files[slot].len() as u64 != size {
            return Err(invalid("MXC component entry size mismatch"));
        }
    }
    if files.iter().any(Vec::is_empty) {
        return Err(invalid("incomplete MXC component inventory"));
    }
    if hash(&files[2]) != executor_digest {
        return Err(invalid("MXC component executor digest mismatch"));
    }
    Ok(VerifiedComponent(files))
}

fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests;
