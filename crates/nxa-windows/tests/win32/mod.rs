//! Win32 bindings for a disposable test fixture only.

mod stdio;

use std::ffi::{OsStr, OsString, c_void};
use std::fs::File;
use std::io;
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{from_mut, from_ref, null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_INSUFFICIENT_BUFFER, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile,
};
use windows_sys::Win32::Security::{
    CreateWellKnownSid, DACL_SECURITY_INFORMATION, EqualSid, FreeSid, GROUP_SECURITY_INFORMATION,
    GetFileSecurityW, GetTokenInformation, LABEL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
    PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SECURITY_MAX_SID_SIZE, SID_AND_ATTRIBUTES,
    TOKEN_APPCONTAINER_INFORMATION, TOKEN_ELEVATION, TOKEN_INFORMATION_CLASS, TOKEN_QUERY,
    TOKEN_USER, TokenAppContainerSid, TokenElevation, TokenUser, WELL_KNOWN_SID_TYPE,
    WinCapabilityInternetClientSid, WinCapabilityPrivateNetworkClientServerSid,
};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_ID_INFO, FileIdInfo,
    GetDriveTypeW, GetFileInformationByHandleEx, GetVolumeInformationW, GetVolumePathNameW,
    ReplaceFileW,
};
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemDirectoryW, GetWindowsDirectoryW};
use windows_sys::Win32::System::SystemServices::SE_GROUP_ENABLED;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess,
    GetExitCodeProcess, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    OpenProcessToken, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, ResumeThread,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

pub(super) use stdio::{Capture, ChildStdio, ProbeOutput};

pub(super) struct Profile {
    name: Vec<u16>,
    sid: PSID,
    network: Option<CapabilitySid>,
}

impl Profile {
    pub(super) fn create(name: &str) -> io::Result<Self> {
        Self::create_with(name, None)
    }

    pub(super) fn with_private_network(name: &str) -> io::Result<Self> {
        Self::create_with(
            name,
            Some(CapabilitySid::new(
                WinCapabilityPrivateNetworkClientServerSid,
            )?),
        )
    }

    pub(super) fn with_internet_client(name: &str) -> io::Result<Self> {
        Self::create_with(
            name,
            Some(CapabilitySid::new(WinCapabilityInternetClientSid)?),
        )
    }

    fn create_with(name: &str, network: Option<CapabilitySid>) -> io::Result<Self> {
        let name = wide_z(OsStr::new(name));
        let mut sid = null_mut();
        let capability = network.as_ref().map(CapabilitySid::attributes);
        // SAFETY: Strings, the output slot, and the optional capability
        // entry and its SID are live for the call.
        let status = unsafe {
            CreateAppContainerProfile(
                name.as_ptr(),
                name.as_ptr(),
                name.as_ptr(),
                capability.as_ref().map_or(null(), from_ref),
                u32::from(capability.is_some()),
                &mut sid,
            )
        };
        hresult(status, "create AppContainer profile")?;
        let profile = Self { name, sid, network };
        if profile.sid.is_null() {
            return Err(io::Error::other(
                "AppContainer profile did not return a SID",
            ));
        }
        Ok(profile)
    }

    pub(super) fn sid_string(&self) -> io::Result<String> {
        // SAFETY: the profile owns a valid SID for its whole lifetime.
        unsafe { sid_string(self.sid) }
    }

    pub(super) fn close(mut self) -> io::Result<()> {
        self.delete()
    }

    fn delete(&mut self) -> io::Result<()> {
        // SAFETY: this is the exact name of the profile created by this test.
        hresult(
            unsafe { DeleteAppContainerProfile(self.name.as_ptr()) },
            "delete AppContainer profile",
        )?;
        self.name.clear();
        Ok(())
    }
}

const SID_WORDS: usize = (SECURITY_MAX_SID_SIZE as usize).div_ceil(size_of::<u32>());

struct CapabilitySid([u32; SID_WORDS]);

impl CapabilitySid {
    fn new(kind: WELL_KNOWN_SID_TYPE) -> io::Result<Self> {
        let mut sid = Self([0; SID_WORDS]);
        let mut bytes = size_of_val(&sid.0) as u32;
        // SAFETY: the array provides aligned writable storage for a SID.
        check(
            unsafe { CreateWellKnownSid(kind, null_mut(), sid.0.as_mut_ptr().cast(), &mut bytes) },
            "create network capability SID",
        )?;
        Ok(sid)
    }

    fn attributes(&self) -> SID_AND_ATTRIBUTES {
        SID_AND_ATTRIBUTES {
            Sid: self.0.as_ptr().cast_mut().cast(),
            Attributes: SE_GROUP_ENABLED as u32,
        }
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        if !self.name.is_empty()
            && let Err(error) = self.delete()
        {
            eprintln!("probe profile cleanup could not be confirmed: {error}");
        }
        if !self.sid.is_null() {
            // SAFETY: the successful profile creation handed ownership to us.
            unsafe { FreeSid(self.sid) };
        }
    }
}

pub(super) fn require_local_ntfs(path: &Path) -> io::Result<()> {
    let path = wide_z(path.as_os_str());
    let mut volume = [0; 512];
    let mut filesystem = [0; 64];
    // SAFETY: output buffers have the advertised capacities.
    check(
        unsafe { GetVolumePathNameW(path.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) },
        "resolve test volume",
    )?;
    // SAFETY: GetVolumePathNameW returned a terminated root path.
    if unsafe { GetDriveTypeW(volume.as_ptr()) } != DRIVE_FIXED {
        return Err(io::Error::other("the probe requires a local fixed drive"));
    }
    // SAFETY: only the bounded filesystem name output is requested.
    check(
        unsafe {
            GetVolumeInformationW(
                volume.as_ptr(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                filesystem.as_mut_ptr(),
                filesystem.len() as u32,
            )
        },
        "query test filesystem",
    )?;
    if !filesystem.starts_with(&[b'N' as u16, b'T' as u16, b'F' as u16, b'S' as u16, 0]) {
        return Err(io::Error::other("the probe requires NTFS"));
    }
    Ok(())
}

pub(super) fn create_directory(path: &Path, sddl: &str) -> io::Result<()> {
    let path = wide_z(path.as_os_str());
    with_fixture_security(sddl, |attributes| {
        // SAFETY: path and descriptor are live. CreateDirectoryW refuses an existing name.
        check(
            unsafe { CreateDirectoryW(path.as_ptr(), attributes) },
            "create fixture directory",
        )
    })
}

pub(super) fn create_fixture_file(path: &Path, sddl: &str) -> io::Result<()> {
    let path = wide_z(path.as_os_str());
    with_fixture_security(sddl, |attributes| {
        // SAFETY: path and descriptor are live; CREATE_NEW never opens an existing name.
        let file = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_WRITE,
                0,
                attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if file == INVALID_HANDLE_VALUE {
            return Err(last_error("create file with fixture ACL"));
        }
        drop(Handle(file));
        Ok(())
    })
}

fn with_fixture_security(
    sddl: &str,
    create: impl FnOnce(&SECURITY_ATTRIBUTES) -> io::Result<()>,
) -> io::Result<()> {
    let sddl = wide_z(OsStr::new(sddl));
    let mut descriptor = null_mut();
    // SAFETY: the input string and writable descriptor slot are live.
    check(
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        },
        "convert fixture ACL",
    )?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.cast(),
        bInheritHandle: 0,
    };
    let result = create(&attributes);
    // SAFETY: ConvertStringSecurityDescriptorToSecurityDescriptorW used LocalAlloc.
    unsafe { LocalFree(descriptor.cast()) };
    result
}

pub(super) fn fixture_file_security(path: &Path) -> io::Result<Vec<u32>> {
    let path = wide_z(path.as_os_str());
    // Query the access policy and integrity label, not the privileged audit SACL.
    let flags = OWNER_SECURITY_INFORMATION
        | GROUP_SECURITY_INFORMATION
        | DACL_SECURITY_INFORMATION
        | LABEL_SECURITY_INFORMATION;
    let mut needed = 0;
    // SAFETY: the terminated path and writable length are live; this sizes the buffer.
    if unsafe { GetFileSecurityW(path.as_ptr(), flags, null_mut(), 0, &mut needed) } != 0 {
        return Err(io::Error::other(
            "unexpected fixture security size response",
        ));
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) || needed == 0 {
        return Err(error);
    }
    // GetFileSecurityW writes a self-relative descriptor, so the snapshot
    // contains no address-dependent pointers. Use DWORD-aligned storage.
    let mut snapshot = vec![0_u32; (needed as usize).div_ceil(size_of::<u32>())];
    // SAFETY: snapshot has at least `needed` writable bytes, and the other
    // inputs and the length output remain live for the call.
    check(
        unsafe {
            GetFileSecurityW(
                path.as_ptr(),
                flags,
                snapshot.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        },
        "read fixture file security descriptor",
    )?;
    snapshot.truncate((needed as usize).div_ceil(size_of::<u32>()));
    Ok(snapshot)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct FixtureFileId(u64, [u8; 16]);

pub(super) fn fixture_file_id(path: &Path) -> io::Result<FixtureFileId> {
    let file = File::open(path)?;
    let mut info = FILE_ID_INFO::default();
    // SAFETY: file owns a live handle and info is a writable FileIdInfo result.
    check(
        unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                from_mut(&mut info).cast(),
                size_of_val(&info) as u32,
            )
        },
        "read fixture file identity",
    )?;
    Ok(FixtureFileId(
        info.VolumeSerialNumber,
        info.FileId.Identifier,
    ))
}

pub(super) fn replace_fixture_file(
    destination: &Path,
    staged: &Path,
    backup: &Path,
) -> io::Result<()> {
    let destination = wide_z(destination.as_os_str());
    let staged = wide_z(staged.as_os_str());
    let backup = wide_z(backup.as_os_str());
    // SAFETY: all pointers refer to live terminated paths; reserved arguments
    // are null. Always request a backup and do not suppress metadata errors.
    if unsafe {
        ReplaceFileW(
            destination.as_ptr(),
            staged.as_ptr(),
            backup.as_ptr(),
            0,
            null(),
            null(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn identity() -> io::Result<String> {
    // SAFETY: GetCurrentProcess produces a pseudo-handle that is not closed.
    let token = open_token(unsafe { GetCurrentProcess() })?;
    let elevation = token_info(&token, TokenElevation)?;
    // SAFETY: the aligned buffer contains TOKEN_ELEVATION for this query.
    if unsafe { (*elevation.as_ptr().cast::<TOKEN_ELEVATION>()).TokenIsElevated } != 0 {
        return Err(io::Error::other(
            "run the AppContainer probe without elevation",
        ));
    }
    let user = token_info(&token, TokenUser)?;
    // SAFETY: the aligned buffer contains TOKEN_USER and its SID until the
    // conversion returns.
    unsafe { sid_string((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid) }
}

fn open_token(process: HANDLE) -> io::Result<Handle> {
    let mut token = null_mut();
    // SAFETY: the process is live and the output handle slot is writable.
    check(
        unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) },
        "open process token",
    )?;
    Ok(Handle(token))
}

fn token_info(token: &Handle, class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<usize>> {
    let mut bytes = 0;
    // SAFETY: a null buffer with length zero requests the required size.
    unsafe { GetTokenInformation(token.0, class, null_mut(), 0, &mut bytes) };
    if bytes == 0 {
        return Err(last_error("size process token information"));
    }
    let mut data = vec![0; (bytes as usize).div_ceil(size_of::<usize>())];
    // SAFETY: the word-aligned buffer has at least the requested capacity.
    check(
        unsafe { GetTokenInformation(token.0, class, data.as_mut_ptr().cast(), bytes, &mut bytes) },
        "read process token information",
    )?;
    Ok(data)
}

unsafe fn sid_string(sid: PSID) -> io::Result<String> {
    let mut text = null_mut();
    // SAFETY: callers provide a live SID; the API writes a LocalAlloc string.
    check(
        unsafe { ConvertSidToStringSidW(sid, &mut text) },
        "convert SID",
    )?;
    let mut len = 0;
    // SAFETY: the API returned a NUL-terminated UTF-16 string.
    let result = unsafe {
        while *text.add(len) != 0 {
            len += 1;
        }
        let value = String::from_utf16(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        value
    };
    result.map_err(io::Error::other)
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns a successfully opened, non-pseudo handle.
        unsafe { CloseHandle(self.0) };
    }
}

struct AttributeList {
    ptr: LPPROC_THREAD_ATTRIBUTE_LIST,
    _storage: Vec<usize>,
}

impl AttributeList {
    fn new(count: u32) -> io::Result<Self> {
        let mut bytes = 0;
        // SAFETY: the null list is the documented size query.
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut bytes) };
        if bytes == 0 {
            return Err(last_error("size process attribute list"));
        }
        let mut storage = vec![0; bytes.div_ceil(size_of::<usize>())];
        let ptr = storage.as_mut_ptr().cast();
        // SAFETY: opaque storage is aligned and sized per the API's query.
        check(
            unsafe { InitializeProcThreadAttributeList(ptr, count, 0, &mut bytes) },
            "initialize process attribute list",
        )?;
        Ok(Self {
            ptr,
            _storage: storage,
        })
    }

    /// The attribute value and anything it references must outlive the list.
    unsafe fn update<T>(&mut self, kind: u32, value: &T) -> io::Result<()> {
        // SAFETY: the initialized list is writable, and the caller guarantees
        // the value has the representation and lifetime required by `kind`.
        check(
            unsafe {
                UpdateProcThreadAttribute(
                    self.ptr,
                    0,
                    kind as usize,
                    from_ref(value).cast(),
                    size_of_val(value),
                    null_mut(),
                    null_mut(),
                )
            },
            "update process attribute list",
        )
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        // SAFETY: the backing buffer and attribute values are still live.
        unsafe { DeleteProcThreadAttributeList(self.ptr) };
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Exited(u32),
    Cancelled,
    TimedOut,
}

pub(super) struct RunOptions<'a> {
    pub deadline: Duration,
    pub ready: Option<&'a Path>,
    pub expected_profile: Option<&'a Profile>,
    pub cancel: Option<&'a AtomicBool>,
}

impl RunOptions<'_> {
    pub fn new(deadline: Duration) -> Self {
        Self {
            deadline,
            ready: None,
            expected_profile: None,
            cancel: None,
        }
    }
}

pub(super) fn run(
    profile: &Profile,
    path: &Path,
    cwd: &Path,
    script: &str,
    env: &[(&str, &OsStr)],
    options: RunOptions<'_>,
    capture: Option<(&mut Capture, ChildStdio)>,
) -> io::Result<Outcome> {
    // SAFETY: null attributes and name create a private, unnamed job.
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return Err(last_error("create sandbox job"));
    }
    let job = Handle(job);
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // Do not enable breakaway; the last close is a cleanup backstop.
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the input points to a complete extended-limit structure.
    check(
        unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                from_ref(&limits).cast(),
                size_of_val(&limits) as u32,
            )
        },
        "set sandbox job limits",
    )?;
    let (mut capture, child_stdio) = match capture {
        Some((capture, child)) => (Some(capture), Some(child)),
        None => (None, None),
    };
    let process = launch(
        profile,
        &job,
        path,
        cwd,
        script,
        env,
        Admission {
            child_stdio: child_stdio.as_ref(),
            expected: options.expected_profile.unwrap_or(profile),
        },
    );
    // Drop the parent's copies of the child handles, including on launch
    // errors, so EOF is not held open by the probe itself.
    drop(child_stdio);
    let outcome =
        process.and_then(|process| watch(&job, &process, &options, capture.as_deref_mut()));
    stop(&job)?;
    if let Some(capture) = capture
        && let Err(error) = capture.finish(Duration::from_secs(5))
    {
        let active = match active_processes(&job) {
            Ok(count) => count.to_string(),
            Err(query_error) => format!("unavailable ({query_error})"),
        };
        return Err(io::Error::new(
            error.kind(),
            format!("{error}; run outcome: {outcome:?}; Job active processes: {active}"),
        ));
    }
    outcome
}

struct Admission<'a> {
    child_stdio: Option<&'a ChildStdio>,
    expected: &'a Profile,
}

fn launch(
    profile: &Profile,
    job: &Handle,
    path: &Path,
    cwd: &Path,
    script: &str,
    env: &[(&str, &OsStr)],
    admission: Admission<'_>,
) -> io::Result<Handle> {
    let mut capability = profile.network.as_ref().map(CapabilitySid::attributes);
    let capability_count = u32::from(capability.is_some());
    let capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: profile.sid,
        Capabilities: capability.as_mut().map_or(null_mut(), from_mut),
        CapabilityCount: capability_count,
        ..SECURITY_CAPABILITIES::default()
    };
    let jobs = [job.0];
    let stdio = admission.child_stdio.map(ChildStdio::handles);
    let mut attributes = AttributeList::new(2 + u32::from(stdio.is_some()))?;
    // SAFETY: the values and their referenced SIDs outlive the attribute list.
    // Win32 only reads the capability SID. Both attributes apply at creation.
    unsafe {
        attributes.update(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &capabilities)?;
        attributes.update(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
        if let Some(handles) = &stdio {
            attributes.update(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handles)?;
        }
    }
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.lpAttributeList = attributes.ptr;
    if let Some([stdin, stdout, stderr]) = stdio {
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = stdin;
        startup.StartupInfo.hStdOutput = stdout;
        startup.StartupInfo.hStdError = stderr;
    }
    let mut process = PROCESS_INFORMATION::default();
    let mut command = wide_z(&super::powershell_command_line(path, script));
    let exe = wide_z(path.as_os_str());
    let cwd = wide_z(cwd.as_os_str());
    let environment = environment(env);
    // SAFETY: paths are terminated; the command buffer is writable; the
    // environment is a double-NUL-terminated UTF-16 block. STARTUPINFOW is
    // the first field of the live STARTUPINFOEXW. Only the explicit list of
    // standard handles, if supplied, is inherited.
    check(
        unsafe {
            CreateProcessW(
                exe.as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                i32::from(stdio.is_some()),
                EXTENDED_STARTUPINFO_PRESENT
                    | CREATE_SUSPENDED
                    | CREATE_UNICODE_ENVIRONMENT
                    | CREATE_NO_WINDOW,
                environment.as_ptr().cast::<c_void>(),
                cwd.as_ptr(),
                &startup.StartupInfo,
                &mut process,
            )
        },
        "create suspended AppContainer process",
    )?;
    let thread = Handle(process.hThread);
    let process = Handle(process.hProcess);
    let token = open_token(process.0)?;
    let actual = token_info(&token, TokenAppContainerSid)?;
    // SAFETY: the query populated this struct. Its SID may be null for a
    // process without an AppContainer token, in which case it is not resumed.
    let sid =
        unsafe { (*actual.as_ptr().cast::<TOKEN_APPCONTAINER_INFORMATION>()).TokenAppContainer };
    if sid.is_null() || unsafe { EqualSid(sid, admission.expected.sid) } == 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "child token does not match the AppContainer profile",
        ));
    }
    // SAFETY: this is the primary thread created suspended by CreateProcessW.
    let previous = unsafe { ResumeThread(thread.0) };
    if previous == u32::MAX {
        return Err(last_error("resume AppContainer process"));
    }
    if previous != 1 {
        return Err(io::Error::other(
            "unexpected AppContainer thread suspend count",
        ));
    }
    Ok(process)
}

fn watch(
    job: &Handle,
    process: &Handle,
    options: &RunOptions<'_>,
    mut capture: Option<&mut Capture>,
) -> io::Result<Outcome> {
    let deadline = Instant::now() + options.deadline;
    loop {
        if let Some(capture) = capture.as_deref_mut() {
            capture.drain()?;
        }
        // SAFETY: `process` is a live handle with wait access.
        match unsafe { WaitForSingleObject(process.0, 25) } {
            WAIT_OBJECT_0 => {
                let mut code = 0;
                // SAFETY: the handle and output slot are valid.
                check(
                    unsafe { GetExitCodeProcess(process.0, &mut code) },
                    "read AppContainer process result",
                )?;
                return Ok(Outcome::Exited(code));
            }
            WAIT_TIMEOUT => {}
            _ => return Err(last_error("wait for AppContainer process")),
        }
        if options
            .cancel
            .is_some_and(|flag| flag.load(Ordering::Acquire))
        {
            return Ok(Outcome::Cancelled);
        }
        if let Some(ready) = options.ready
            && ready.try_exists()?
            && active_processes(job)? >= 2
        {
            return Ok(Outcome::Cancelled);
        }
        if Instant::now() >= deadline {
            return Ok(Outcome::TimedOut);
        }
    }
}

fn active_processes(job: &Handle) -> io::Result<u32> {
    let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    // SAFETY: the live job and bounded, correctly typed output are valid.
    check(
        unsafe {
            QueryInformationJobObject(
                job.0,
                JobObjectBasicAccountingInformation,
                from_mut(&mut accounting).cast(),
                size_of_val(&accounting) as u32,
                null_mut(),
            )
        },
        "query sandbox job accounting",
    )?;
    Ok(accounting.ActiveProcesses)
}

fn stop(job: &Handle) -> io::Result<()> {
    if active_processes(job)? == 0 {
        return Ok(());
    }
    // SAFETY: this unnamed job owns only the probe's processes.
    let result = check(
        unsafe { TerminateJobObject(job.0, 1) },
        "terminate sandbox job",
    );
    if result.is_err() && active_processes(job)? != 0 {
        result?;
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while active_processes(job)? != 0 {
        if Instant::now() >= deadline {
            return Err(io::Error::other(
                "probe process-tree cleanup could not be confirmed",
            ));
        }
        thread::sleep(Duration::from_millis(25));
    }
    Ok(())
}

fn environment(entries: &[(&str, &OsStr)]) -> Vec<u16> {
    let mut entries = entries.to_vec();
    entries.sort_unstable_by_key(|(name, _)| name.to_ascii_uppercase());
    let mut block = Vec::new();
    for (name, value) in entries {
        block.extend(name.encode_utf16());
        block.push(b'=' as u16);
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

pub(super) fn system_directory() -> io::Result<PathBuf> {
    directory(GetSystemDirectoryW)
}

pub(super) fn windows_directory() -> io::Result<PathBuf> {
    directory(GetWindowsDirectoryW)
}

fn directory(get: unsafe extern "system" fn(*mut u16, u32) -> u32) -> io::Result<PathBuf> {
    let mut path = [0; 512];
    // SAFETY: both directory APIs take a writable UTF-16 buffer and capacity.
    let len = unsafe { get(path.as_mut_ptr(), path.len() as u32) } as usize;
    if len == 0 {
        return Err(last_error("read Windows system path"));
    }
    if len >= path.len() {
        return Err(io::Error::other(
            "Windows system path is too long for the probe",
        ));
    }
    Ok(OsString::from_wide(&path[..len]).into())
}

fn wide_z(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain([0]).collect()
}

fn check(value: i32, operation: &str) -> io::Result<()> {
    if value == 0 {
        Err(last_error(operation))
    } else {
        Ok(())
    }
}

fn last_error(operation: &str) -> io::Error {
    let error = io::Error::last_os_error();
    io::Error::other(format!("{operation}: {error}"))
}

fn hresult(value: i32, operation: &str) -> io::Result<()> {
    if value == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{operation}: HRESULT 0x{:08x}",
            value as u32
        )))
    }
}
