//! Compare disposable fixture descriptors without printing their SIDs or ACE bodies.

use std::io;
use std::mem::size_of_val;
use std::ptr::{from_mut, null_mut};

use windows_sys::Win32::Security::{
    ACE_HEADER, ACL_SIZE_INFORMATION, AclSizeInformation, GetAce, GetAclInformation,
    GetSecurityDescriptorControl, GetSecurityDescriptorDacl,
};

#[derive(Debug)]
struct Header {
    descriptor_revision: u32,
    control: u16,
    dacl: &'static str,
    acl: Option<AclHeader>,
}

#[derive(Debug)]
struct AclHeader {
    revision: u8,
    bytes: u16,
    ace_count: u32,
    bytes_used: u32,
    bytes_free: u32,
}

struct Snapshot {
    header: Header,
    aces: Vec<Vec<u8>>,
}

pub(super) fn report(
    original: &[u32],
    stage: &[u32],
    published: &[u32],
    backup: io::Result<Vec<u32>>,
) {
    eprintln!(
        "DACL raw equality: original/stage={}; original/published={}; stage/published={}; original/backup={:?}",
        original == stage,
        original == published,
        stage == published,
        backup.as_ref().map(|raw| raw == original)
    );
    let original = describe("original", original);
    let stage = describe("stage", stage);
    let published = describe("published", published);
    let backup = match backup {
        Ok(raw) => describe("backup", &raw),
        Err(error) => {
            eprintln!("DACL backup unavailable: {error}");
            None
        }
    };

    for (label, before, after) in [
        ("original/published", &original, &published),
        ("stage/published", &stage, &published),
        ("original/backup", &original, &backup),
    ] {
        if let (Some(before), Some(after)) = (before, after) {
            report_changes(label, before, after);
        }
    }
}

fn describe(label: &str, raw: &[u32]) -> Option<Snapshot> {
    match parse(raw) {
        Ok(snapshot) => {
            let header = &snapshot.header;
            eprint!(
                "DACL {label}: descriptor rev={}, control={:#06x}, DACL={}",
                header.descriptor_revision, header.control, header.dacl
            );
            if let Some(acl) = &header.acl {
                eprint!(
                    ", ACL rev={}, size={}, ACE count={}, used={}, free={}",
                    acl.revision, acl.bytes, acl.ace_count, acl.bytes_used, acl.bytes_free
                );
            }
            eprintln!();
            Some(snapshot)
        }
        Err(error) => {
            eprintln!("DACL {label} could not be inspected: {error}");
            None
        }
    }
}

fn report_changes(label: &str, before: &Snapshot, after: &Snapshot) {
    let same_ordered = before.aces == after.aces;
    let same_unordered = same_ordered || {
        let mut before: Vec<_> = before.aces.iter().map(Vec::as_slice).collect();
        let mut after: Vec<_> = after.aces.iter().map(Vec::as_slice).collect();
        before.sort_unstable();
        after.sort_unstable();
        before == after
    };
    eprintln!(
        "DACL {label}: descriptor control XOR={:#06x}, ordered ACEs same={same_ordered}, ACE multiset same={same_unordered}",
        before.header.control ^ after.header.control
    );
    for index in 0..before.aces.len().max(after.aces.len()) {
        let a = before.aces.get(index);
        let b = after.aces.get(index);
        if a != b {
            // Only ACE header fields are logged. A changed body can include
            // principals, permissions, or conditional data.
            let header = |ace: &Vec<u8>| (ace[0], ace[1], ace.len());
            eprintln!(
                "DACL {label} ACE[{index}] differs: {:?} -> {:?} (type, flags, bytes); body same={}",
                a.map(header),
                b.map(header),
                a.zip(b).is_some_and(|(a, b)| a[4..] == b[4..])
            );
        }
    }
}

fn parse(raw: &[u32]) -> io::Result<Snapshot> {
    let mut data = raw.to_vec(); // The Win32 query signatures take mutable descriptor pointers.
    let descriptor = data.as_mut_ptr().cast();
    let mut control = 0;
    let mut revision = 0;
    let mut present = 0;
    let mut defaulted = 0;
    let mut acl = null_mut();
    // SAFETY: inputs are aligned copies of descriptors returned by
    // GetFileSecurityW; both queries leave the descriptor intact.
    if unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) } == 0
        || unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted) }
            == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut header = Header {
        descriptor_revision: revision,
        control,
        dacl: if present == 0 { "absent" } else { "null" },
        acl: None,
    };
    let mut aces = Vec::new();
    if present != 0 && !acl.is_null() {
        let mut size: ACL_SIZE_INFORMATION = Default::default();
        // SAFETY: GetSecurityDescriptorDacl returned a live ACL in `data`.
        if unsafe {
            GetAclInformation(
                acl,
                from_mut(&mut size).cast(),
                size_of_val(&size) as u32,
                AclSizeInformation,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the ACL pointer remains valid while `data` is retained.
        let acl_header = unsafe { *acl };
        header.dacl = "present";
        header.acl = Some(AclHeader {
            revision: acl_header.AclRevision,
            bytes: acl_header.AclSize,
            ace_count: size.AceCount,
            bytes_used: size.AclBytesInUse,
            bytes_free: size.AclBytesFree,
        });
        for index in 0..size.AceCount {
            let mut ace = null_mut();
            // SAFETY: the index is within the observed ACL and the output
            // slot is live.
            if unsafe { GetAce(acl, index, &mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: in-range GetAce returns a full ACE with a native header
            // in the live ACL. Copy it without logging the body.
            let bytes = unsafe { usize::from((*ace.cast::<ACE_HEADER>()).AceSize) };
            if bytes < size_of::<ACE_HEADER>() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "short fixture ACE",
                ));
            }
            // SAFETY: the ACE header describes its byte extent in the ACL.
            aces.push(unsafe { std::slice::from_raw_parts(ace.cast::<u8>(), bytes) }.to_vec());
        }
    }
    Ok(Snapshot { header, aces })
}
