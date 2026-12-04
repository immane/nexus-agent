//! Private host data, separate from the project file-tool policy.

use std::ffi::{OsStr, c_void};
use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::{offset_of, size_of};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{NonNull, null_mut};
use std::sync::Arc;

use windows_sys::Wdk::Storage::FileSystem::{
    FILE_CREATE, FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_IF,
};
use windows_sys::Win32::Foundation::{ERROR_SHARING_VIOLATION, ERROR_SUCCESS, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACL, ACL_SIZE_INFORMATION, AclSizeInformation, DACL_SECURITY_INFORMATION,
    EqualSid, GetAclInformation, GetLengthSid, GetSecurityDescriptorControl,
    GetSecurityDescriptorOwner, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSID,
    SE_DACL_PRESENT, SE_DACL_PROTECTED, SECURITY_DESCRIPTOR, SECURITY_MAX_SID_SIZE, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_ALL_ACCESS, FILE_ATTRIBUTE_READONLY, FILE_GENERIC_WRITE, FILE_LIST_DIRECTORY,
    FILE_READ_DATA, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TRAVERSE, FILE_WRITE_DATA,
    READ_CONTROL,
};
use windows_sys::Win32::System::Memory::LocalSize;
use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::create::{Stage, disposition};
use super::{
    BoundRoot, FileIdentity, check_opened_type, file_identity, file_stamp, open_at,
    open_at_with_security, split_child,
};

#[cfg(feature = "mxc-internal")]
mod ephemeral;
#[cfg(feature = "mxc-internal")]
pub(crate) use ephemeral::EphemeralFile;

// The canonical 8.3 spelling needs no automatic short-name alias.
pub(crate) const WRITER_LOCK: &str = "NXA.LCK";

/// An app-owned NTFS directory with an explicit, protected current-user DACL.
///
/// This is discretionary access control, not encryption or isolation from
/// the same user, administrators, or privileged system services. The caller
/// supplies a trusted local application-data parent outside project scope.
pub struct PrivateDirectory {
    directory: File,
    ancestors: Vec<File>,
    base: Arc<[File]>,
}

impl PrivateDirectory {
    /// Bind one private child under an existing fixed NTFS parent. Refuse
    /// unsafe existing directories instead of repairing their ACLs.
    pub fn open_or_create(parent: &Path, name: &OsStr) -> io::Result<Self> {
        Self::open_under(&BoundRoot::open(parent)?, name)
    }

    pub(crate) fn open_under(parent: &BoundRoot, name: &OsStr) -> io::Result<Self> {
        Ok(Self {
            directory: open_private_directory(parent.parent(&[]), name)?,
            ancestors: Vec::new(),
            base: Arc::clone(&parent.directories),
        })
    }

    /// Bind one private child under this verified directory without reopening
    /// the parent by name. The caller supplies a trusted store name.
    pub fn open_child(&self, name: &OsStr) -> io::Result<Self> {
        verify_descriptor(&self.directory, &SecurityDescriptor::current_user()?)?;
        let mut ancestors = self
            .ancestors
            .iter()
            .map(File::try_clone)
            .collect::<io::Result<Vec<_>>>()?;
        ancestors.push(self.directory.try_clone()?);
        Ok(Self {
            directory: open_private_directory(&self.directory, name)?,
            ancestors,
            base: Arc::clone(&self.base),
        })
    }

    pub(crate) fn identity(&self) -> io::Result<FileIdentity> {
        file_identity(&self.directory)
    }

    pub(crate) fn dos_path(&self) -> io::Result<std::path::PathBuf> {
        super::names::dos_path(&self.directory)
    }

    /// Read a bounded private regular file. Only a missing leaf yields `None`.
    pub fn read(&self, name: &OsStr, limit: usize) -> io::Result<Option<Vec<u8>>> {
        let name = data_component(name)?;
        let security = SecurityDescriptor::current_user()?;
        verify_descriptor(&self.directory, &security)?;
        let file = match open_at(
            &self.directory,
            &name,
            FILE_READ_DATA | READ_CONTROL,
            FILE_SHARE_READ,
            FILE_OPEN,
            FILE_NON_DIRECTORY_FILE,
        ) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        verify_descriptor(&file, &security)?;
        let stamp = file_stamp(&file)?;
        if !stamp.has_single_link() {
            return Err(not_private());
        }
        if stamp.size > limit as u64 {
            return Err(too_large());
        }
        let mut bytes = Vec::new();
        (&file)
            .take((limit as u64).saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() > limit {
            return Err(too_large());
        }
        verify_descriptor(&file, &security)?;
        verify_descriptor(&self.directory, &security)?;
        if file_stamp(&file)? != stamp {
            return Err(not_private());
        }
        Ok(Some(bytes))
    }

    /// Try to acquire the store's exclusive writer handle without waiting
    /// for a competing holder. The empty lock file persists; closing the
    /// handle releases ownership without removing or replacing the file.
    pub fn try_writer(&self) -> io::Result<PrivateWriter<'_>> {
        let security = SecurityDescriptor::current_user()?;
        verify_descriptor(&self.directory, &security)?;
        let leaf = component(OsStr::new(WRITER_LOCK))?;
        let lock = open_at_with_security(
            &self.directory,
            &leaf,
            FILE_READ_DATA | FILE_WRITE_DATA | READ_CONTROL,
            0, // Require data access with no sharing, including no delete.
            FILE_OPEN_IF,
            FILE_NON_DIRECTORY_FILE,
            Some(&security),
        )
        .map_err(|error| {
            if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) {
                io::Error::new(io::ErrorKind::WouldBlock, "private NTFS writer is busy")
            } else {
                error
            }
        })?;
        verify_descriptor(&lock, &security)?;
        let stamp = file_stamp(&lock)?;
        if !stamp.has_single_link() || stamp.size != 0 {
            return Err(not_private());
        }
        Ok(PrivateWriter {
            store: self,
            _lock: lock,
        })
    }

    /// Hold a private directory's exclusive writer lock for the life of a
    /// host service. This pin keeps the directory and its ancestry bound.
    pub fn lease(self) -> io::Result<PrivateLease> {
        let lock = self.try_writer()?._lock;
        Ok(PrivateLease {
            _lock: lock,
            _directory: self,
        })
    }
}

/// Exclusive ownership guard for one host service, released on close.
pub struct PrivateLease {
    _lock: File,
    _directory: PrivateDirectory,
}

fn open_private_directory(base: &File, name: &OsStr) -> io::Result<File> {
    let name = component(name)?;
    let security = SecurityDescriptor::current_user()?;
    let open = || {
        open_at(
            base,
            &name,
            FILE_TRAVERSE | FILE_LIST_DIRECTORY | READ_CONTROL,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            FILE_OPEN,
            FILE_DIRECTORY_FILE,
        )
    };
    let directory = match open() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match open_at_with_security(
                base,
                &name,
                FILE_TRAVERSE | FILE_LIST_DIRECTORY | READ_CONTROL,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                FILE_CREATE,
                FILE_DIRECTORY_FILE,
                Some(&security),
            ) {
                // Another creator may have won. Only accept their object
                // after the same descriptor and reparse checks.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => open()?,
                result => result?,
            }
        }
        result => result?,
    };
    let directory = check_opened_type(directory, true)?;
    verify_descriptor(&directory, &security)?;
    Ok(directory)
}

/// Exclusive writer for cooperating users of a private directory. It is not
/// a lock on individual data files against unrelated same-user programs.
pub struct PrivateWriter<'a> {
    store: &'a PrivateDirectory,
    _lock: File,
}

impl PrivateWriter<'_> {
    /// Bounded enumeration through the pinned private directory handle.
    pub fn list(&self, limit: usize) -> io::Result<super::DirectoryListing> {
        let directory = &self.store.directory;
        let security = SecurityDescriptor::current_user()?;
        verify_descriptor(directory, &security)?;
        super::directory::check_limit(limit)?;
        let listing = super::directory::scan(directory, limit)?;
        verify_descriptor(directory, &security)?;
        Ok(listing)
    }

    /// Hold the verified old private file without sharing so it can be
    /// retired by handle after publishing a new, distinct name.
    pub fn prepare_retirement(
        &self,
        name: &OsStr,
        expected: &[u8],
    ) -> io::Result<PrivateRetirement<'_>> {
        let name = data_component(name)?;
        let security = SecurityDescriptor::current_user()?;
        let directory = &self.store.directory;
        verify_descriptor(directory, &security)?;
        let file = open_at(
            directory,
            &name,
            FILE_READ_DATA | READ_CONTROL | DELETE,
            0,
            FILE_OPEN,
            FILE_NON_DIRECTORY_FILE,
        )?;
        verify_descriptor(&file, &security)?;
        let stamp = file_stamp(&file)?.validate_replaceable()?;
        if stamp.size != expected.len() as u64 {
            return Err(not_private());
        }
        let mut buffer = [0; 8192];
        for part in expected.chunks(buffer.len()) {
            (&file).read_exact(&mut buffer[..part.len()])?;
            if buffer[..part.len()] != *part {
                return Err(not_private());
            }
        }
        if file_stamp(&file)? != stamp {
            return Err(not_private());
        }
        Ok(PrivateRetirement {
            file,
            directory,
            security,
            stamp,
        })
    }

    /// Stage an owner-only file, flush it and publish without replacing any
    /// existing name. This does not promise crash durability of the rename.
    pub fn create_new(&mut self, name: &OsStr, contents: &[u8]) -> io::Result<()> {
        self.publish_new(name, contents, None)
    }

    /// Use a reserved staging name so a caller can recognize and retire an
    /// abandoned stage after a process exit. Neither name may already exist.
    pub fn create_new_with_staging(
        &self,
        name: &OsStr,
        contents: &[u8],
        staging: &OsStr,
    ) -> io::Result<()> {
        self.publish_new(name, contents, Some(data_component(staging)?))
    }

    fn publish_new(
        &self,
        name: &OsStr,
        contents: &[u8],
        staging: Option<Vec<u16>>,
    ) -> io::Result<()> {
        let name = data_component(name)?;
        let security = SecurityDescriptor::current_user()?;
        let directory = &self.store.directory;
        verify_descriptor(directory, &security)?;
        let stage = match staging {
            Some(staging) => Stage::create_named(directory, &staging, Some(&security)),
            None => Stage::create(directory, Some(&security)),
        }?;
        if let Err(error) = verify_descriptor(&stage.file, &security) {
            return Err(stage.discard(error));
        }
        stage.publish(&name, contents, || verify_descriptor(directory, &security))?;
        Ok(())
    }

    /// Append to an existing private file only when its complete bytes match
    /// `expected`. Validation and data I/O use the same unshared handle.
    /// A write or flush failure may leave some or all of the requested bytes
    /// present; reopen and reconcile rather than automatically retrying.
    pub fn append_existing(
        &mut self,
        name: &OsStr,
        expected: &[u8],
        data: &[u8],
        limit: usize,
    ) -> io::Result<()> {
        if expected
            .len()
            .checked_add(data.len())
            .is_none_or(|length| length > limit)
        {
            return Err(too_large());
        }
        let name = data_component(name)?;
        let security = SecurityDescriptor::current_user()?;
        let directory = &self.store.directory;
        verify_descriptor(directory, &security)?;
        let mut file = open_at(
            directory,
            &name,
            FILE_READ_DATA | FILE_GENERIC_WRITE,
            0,
            FILE_OPEN,
            FILE_NON_DIRECTORY_FILE,
        )?;
        verify_descriptor(&file, &security)?;
        let stamp = file_stamp(&file)?;
        if !stamp.has_single_link() || stamp.attributes & FILE_ATTRIBUTE_READONLY != 0 {
            return Err(not_private());
        }
        if stamp.size != expected.len() as u64 {
            return Err(changed_journal());
        }
        let mut buffer = [0u8; 8192];
        for expected in expected.chunks(buffer.len()) {
            let current = &mut buffer[..expected.len()];
            file.read_exact(current)?;
            if current != expected {
                return Err(changed_journal());
            }
        }
        verify_descriptor(&file, &security)?;
        verify_descriptor(directory, &security)?;
        if file_stamp(&file)? != stamp {
            return Err(changed_journal());
        }
        // The size check and exact read left this synchronous handle at
        // EOF. No name-based reopen or truncate occurs.
        if file.write_all(data).and_then(|()| file.sync_all()).is_err() {
            return Err(io::Error::other(
                "private NTFS append is uncertain; reopen required",
            ));
        }
        Ok(())
    }
}

/// Dropping this handle without committing leaves the original entry intact.
pub struct PrivateRetirement<'a> {
    file: File,
    directory: &'a File,
    security: SecurityDescriptor,
    stamp: super::FileStamp,
}

impl PrivateRetirement<'_> {
    /// Unlink only the opened object. Never delete whatever is now at a path.
    pub fn retire(self) -> io::Result<()> {
        verify_descriptor(&self.file, &self.security)?;
        verify_descriptor(self.directory, &self.security)?;
        if file_stamp(&self.file)? != self.stamp {
            return Err(not_private());
        }
        disposition(&self.file)
    }
}

fn changed_journal() -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        "private NTFS append target changed",
    )
}

fn data_component(name: &OsStr) -> io::Result<Vec<u16>> {
    if name.eq_ignore_ascii_case(WRITER_LOCK) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "private NTFS writer lock name is reserved",
        ));
    }
    component(name)
}

fn component(name: &OsStr) -> io::Result<Vec<u16>> {
    let wide: Vec<_> = name.encode_wide().collect();
    let (_, parents) = split_child(&wide)?;
    if !parents.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected one private NTFS entry name",
        ));
    }
    Ok(wide)
}

fn too_large() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "private file exceeds read limit",
    )
}

fn not_private() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "NTFS entry does not have the required private access policy",
    )
}

struct LocalAllocation(NonNull<c_void>);

impl LocalAllocation {
    fn new(ptr: *mut c_void) -> io::Result<Self> {
        NonNull::new(ptr).map(Self).ok_or_else(not_private)
    }
}

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: this type owns one allocation from a LocalFree-compatible API.
        unsafe { LocalFree(self.0.as_ptr()) };
    }
}

pub(super) struct SecurityDescriptor(LocalAllocation);

impl SecurityDescriptor {
    fn current_user() -> io::Result<Self> {
        let sid = current_user_sid_text()?;
        // P suppresses inheritance. No ACE is inheritable; each managed
        // directory and file is created with its own explicit descriptor.
        Self::from_sddl(&format!("O:{sid}D:P(A;;FA;;;{sid})"))
    }

    fn from_sddl(sddl: &str) -> io::Result<Self> {
        let wide: Vec<_> = sddl.encode_utf16().chain([0]).collect();
        let mut descriptor = null_mut();
        // SAFETY: the input is terminated and the descriptor output is live.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(LocalAllocation::new(descriptor)?))
    }

    pub(super) fn as_ptr(&self) -> *const SECURITY_DESCRIPTOR {
        self.0.0.as_ptr().cast()
    }

    fn explicit_owner(&self) -> io::Result<PSID> {
        let mut owner = null_mut();
        let mut defaulted = 0;
        // SAFETY: this descriptor stays live and both required outputs are
        // writable. The returned SID is borrowed from this descriptor.
        if unsafe {
            GetSecurityDescriptorOwner(self.as_ptr().cast_mut().cast(), &mut owner, &mut defaulted)
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if owner.is_null() || defaulted != 0 {
            return Err(not_private());
        }
        Ok(owner)
    }
}

fn current_user_sid_text() -> io::Result<String> {
    let mut token = null_mut();
    // SAFETY: uses the current process pseudo-handle and a valid output slot.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: success returned an owned real token handle.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    const WORDS: usize =
        (size_of::<TOKEN_USER>() + SECURITY_MAX_SID_SIZE as usize).div_ceil(size_of::<usize>());
    let mut buffer = [0usize; WORDS];
    let mut used = 0;
    // SAFETY: the aligned buffer can hold TOKEN_USER and the largest SID.
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of::<[usize; WORDS]>() as u32,
            &mut used,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut text = null_mut();
    // SAFETY: the successful token query wrote TOKEN_USER and a live SID.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    // SAFETY: the SID's backing buffer and output slot are live.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let text = LocalAllocation::new(text.cast())?;
    let mut wide = Vec::new();
    // Win32 returns a terminated numeric SID string.
    let ptr = text.0.as_ptr().cast::<u16>();
    for index in 0..184 {
        // SAFETY: the string remains live; stop before reading past its NUL.
        let unit = unsafe { *ptr.add(index) };
        if unit == 0 {
            return String::from_utf16(&wide).map_err(|_| not_private());
        }
        wide.push(unit);
    }
    Err(not_private())
}

fn verify_descriptor(file: &File, expected: &SecurityDescriptor) -> io::Result<()> {
    let expected_owner = expected.explicit_owner()?;
    let mut descriptor = null_mut();
    let mut owner = null_mut();
    let mut acl = null_mut();
    // SAFETY: the handle was opened with READ_CONTROL and output slots are live.
    let result = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor,
        )
    };
    if result != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    let descriptor = LocalAllocation::new(descriptor)?;
    let mut control = 0;
    let mut revision = 0;
    // SAFETY: owner and ACL point into the returned descriptor, which is live.
    if owner.is_null()
        || acl.is_null()
        || unsafe { EqualSid(owner, expected_owner) } == 0
        || unsafe {
            GetSecurityDescriptorControl(descriptor.0.as_ptr(), &mut control, &mut revision)
        } == 0
        || control & (SE_DACL_PRESENT | SE_DACL_PROTECTED) != (SE_DACL_PRESENT | SE_DACL_PROTECTED)
    {
        return Err(not_private());
    }

    let base = descriptor.0.as_ptr().cast::<u8>();
    // SAFETY: GetSecurityInfo returned a live LocalFree-owned allocation.
    let capacity = unsafe { LocalSize(descriptor.0.as_ptr()) };
    let ace_start = acl
        .addr()
        .checked_sub(base.addr())
        .and_then(|offset| offset.checked_add(size_of::<ACL>()))
        .filter(|end| *end <= capacity)
        .ok_or_else(not_private)?;

    let mut info = ACL_SIZE_INFORMATION::default();
    // SAFETY: GetSecurityInfo supplies the nonnull ACL within the live
    // descriptor. The output points to an initialized size-info struct.
    if unsafe {
        GetAclInformation(
            acl,
            (&mut info as *mut ACL_SIZE_INFORMATION).cast(),
            size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    } == 0
        || info.AceCount != 1
    {
        return Err(not_private());
    }
    // SAFETY: the explicit owner SID is borrowed from the live, expected
    // descriptor built by Win32 from the current user's SID.
    let sid_len = unsafe { GetLengthSid(expected_owner) } as usize;
    let ace_len = offset_of!(ACCESS_ALLOWED_ACE, SidStart) + sid_len;
    if sid_len == 0
        || sid_len > SECURITY_MAX_SID_SIZE as usize
        || info.AclBytesInUse as usize != size_of::<ACL>() + ace_len
        || ace_len > capacity - ace_start
    {
        return Err(not_private());
    }
    // SAFETY: AclBytesInUse covers the one initialized ACE after the ACL
    // header; the full range has also been checked against the allocation.
    let ace = unsafe { std::slice::from_raw_parts(base.add(ace_start), ace_len) };
    // SAFETY: Win32 returned this SID's byte length; expected stays live.
    let owner_sid = unsafe { std::slice::from_raw_parts(expected_owner.cast::<u8>(), sid_len) };
    if is_private_owner_ace(ace, owner_sid) {
        Ok(())
    } else {
        Err(not_private())
    }
}

fn is_private_owner_ace(ace: &[u8], owner: &[u8]) -> bool {
    const _: () = assert!(offset_of!(ACCESS_ALLOWED_ACE, SidStart) == 8);
    let [kind, flags, size_lo, size_hi, a, b, c, d, sid @ ..] = ace else {
        return false;
    };
    u32::from(*kind) == ACCESS_ALLOWED_ACE_TYPE
        && *flags == 0
        && usize::from(u16::from_le_bytes([*size_lo, *size_hi])) == ace.len()
        && u32::from_le_bytes([*a, *b, *c, *d]) == FILE_ALL_ACCESS
        && sid == owner
}

#[cfg(test)]
mod tests;
