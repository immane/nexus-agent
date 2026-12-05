//! WinHTTP transport for the fixed component release. No network access
//! occurs unless the private installation calls the fetch callback.

use std::ffi::c_void;
use std::io::{self, Cursor};
use std::mem::size_of;
use std::ptr::{NonNull, null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_AUTHENTICATION, WINHTTP_DISABLE_COOKIES,
    WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_ESCAPE_DISABLE, WINHTTP_FLAG_SECURE,
    WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
    WINHTTP_OPTION_CONNECT_RETRIES, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};

use super::{MAX_LOCATION_BYTES, Reply, invalid, is_asset_redirect, request_asset};
use crate::mxc::component::MAX_ARCHIVE_BYTES;

const IO_TIMEOUT_MS: i32 = 5_000;
const DOWNLOAD_BUDGET: Duration = Duration::from_secs(40);
const HEADERS: *const u16 = windows_sys::core::w!("Accept: application/octet-stream\r\n");

pub(in crate::mxc::component) fn download_release() -> io::Result<Cursor<Vec<u8>>> {
    let deadline = Instant::now() + DOWNLOAD_BUDGET;
    // SAFETY: static NUL-terminated user agent, no explicit proxy name or
    // bypass list; the synchronous session honors Windows proxy settings.
    let session = HttpHandle::new(unsafe {
        WinHttpOpen(
            windows_sys::core::w!("nxa Windows Beta"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        )
    })?;
    session.option(
        WINHTTP_OPTION_SECURE_PROTOCOLS,
        WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
    )?;
    session.option(WINHTTP_OPTION_CONNECT_RETRIES, 1)?;
    // SAFETY: session is live and no arguments refer to external memory.
    check(unsafe {
        WinHttpSetTimeouts(
            session.raw(),
            IO_TIMEOUT_MS,
            IO_TIMEOUT_MS,
            IO_TIMEOUT_MS,
            IO_TIMEOUT_MS,
        )
    })?;
    let request = request_asset(|host, path| {
        check_deadline(deadline)?;
        let request = Request::get(&session, host, path)?;
        match request.status()? {
            200 => Ok(Reply::Body(request)),
            status if is_asset_redirect(status) => Ok(Reply::Redirect(request.location()?)),
            status => Err(io::Error::other(format!(
                "MXC release request failed (HTTP {status})"
            ))),
        }
    })?;
    request.read_archive(deadline).map(Cursor::new)
}

struct HttpHandle(NonNull<c_void>);

impl HttpHandle {
    fn new(raw: *mut c_void) -> io::Result<Self> {
        NonNull::new(raw)
            .map(Self)
            .ok_or_else(io::Error::last_os_error)
    }

    fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    fn option(&self, name: u32, value: u32) -> io::Result<()> {
        // SAFETY: each caller passes a DWORD option and the size of a DWORD;
        // the live handle and value remain valid for this synchronous call.
        check(unsafe {
            WinHttpSetOption(
                self.raw(),
                name,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            )
        })
    }
}

impl Drop for HttpHandle {
    fn drop(&mut self) {
        // SAFETY: this owns exactly one valid WinHTTP handle.
        unsafe { WinHttpCloseHandle(self.raw()) };
    }
}

struct Request<'a> {
    // Drop order: close the request before its connection and session.
    request: HttpHandle,
    _connection: HttpHandle,
    _session: &'a HttpHandle,
}

impl<'a> Request<'a> {
    fn get(session: &'a HttpHandle, host: &str, path: &str) -> io::Result<Self> {
        let terminated = |value: &str| value.encode_utf16().chain([0]).collect::<Vec<_>>();
        let host = terminated(host);
        let path = terminated(path);
        // SAFETY: the session is live and both host and path originate
        // from the fixed release policy, with NUL-terminated buffers.
        let connection =
            HttpHandle::new(unsafe { WinHttpConnect(session.raw(), host.as_ptr(), 443, 0) })?;
        // SAFETY: the connection is live, path is terminated, and all
        // optional string pointers are null (no referer or default override).
        let request = HttpHandle::new(unsafe {
            WinHttpOpenRequest(
                connection.raw(),
                windows_sys::core::w!("GET"),
                path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
            )
        })?;
        request.option(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES,
        )?;
        // SAFETY: the request is live, headers are static and terminated,
        // and the request has no body or credentials.
        check(unsafe { WinHttpSendRequest(request.raw(), HEADERS, u32::MAX, null(), 0, 0, 0) })?;
        // SAFETY: synchronous request with no borrowed body.
        check(unsafe { WinHttpReceiveResponse(request.raw(), null_mut()) })?;
        Ok(Self {
            request,
            _connection: connection,
            _session: session,
        })
    }

    fn status(&self) -> io::Result<u32> {
        let mut number = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: FLAG_NUMBER requests a DWORD and the output buffer holds
        // exactly that type. Optional header name and index are absent.
        check(unsafe {
            WinHttpQueryHeaders(
                self.request.raw(),
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut number).cast(),
                &mut size,
                null_mut(),
            )
        })?;
        Ok(number)
    }

    fn location(&self) -> io::Result<String> {
        let mut location = [0u16; MAX_LOCATION_BYTES + 1];
        let mut size = size_of::<[u16; MAX_LOCATION_BYTES + 1]>() as u32;
        // SAFETY: size bounds the writable UTF-16 buffer in bytes; it is
        // initialized so terminator inspection cannot read undefined bytes.
        check(unsafe {
            WinHttpQueryHeaders(
                self.request.raw(),
                WINHTTP_QUERY_LOCATION,
                null(),
                location.as_mut_ptr().cast(),
                &mut size,
                null_mut(),
            )
        })?;
        let units = size as usize / size_of::<u16>();
        if !size.is_multiple_of(size_of::<u16>() as u32)
            || units == 0
            || units > MAX_LOCATION_BYTES
            || location[units] != 0
        {
            return Err(invalid("invalid MXC release redirect header"));
        }
        String::from_utf16(&location[..units])
            .map_err(|_| invalid("invalid MXC release redirect header"))
    }

    fn read_archive(&self, deadline: Instant) -> io::Result<Vec<u8>> {
        let mut archive = Vec::new();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            check_deadline(deadline)?;
            let capacity = chunk.len().min(MAX_ARCHIVE_BYTES + 1 - archive.len());
            let mut count = 0;
            // SAFETY: capacity is within the live initialized chunk and
            // count is a separate DWORD out-parameter.
            check(unsafe {
                WinHttpReadData(
                    self.request.raw(),
                    chunk.as_mut_ptr().cast(),
                    capacity as u32,
                    &mut count,
                )
            })?;
            check_deadline(deadline)?;
            if count == 0 {
                return Ok(archive);
            }
            if count as usize > capacity || count as usize > MAX_ARCHIVE_BYTES - archive.len() {
                return Err(invalid("MXC release archive exceeds the size limit"));
            }
            archive.extend_from_slice(&chunk[..count as usize]);
        }
    }
}

fn check(value: i32) -> io::Result<()> {
    if value == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn check_deadline(deadline: Instant) -> io::Result<()> {
    if Instant::now() >= deadline {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "MXC release download exceeded its time budget",
        ))
    } else {
        Ok(())
    }
}
