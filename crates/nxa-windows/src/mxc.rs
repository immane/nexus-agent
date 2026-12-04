//! Request, admission, and component verification for the Windows Beta MXC boundary.

use std::io;

mod admission;
#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "mxc-beta"
))]
pub mod beta;
#[cfg(feature = "mxc-component")]
pub mod component;
#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
mod launcher;
mod request;
#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub use launcher::probe_config;
#[cfg(all(
    target_os = "windows",
    target_arch = "x86_64",
    target_env = "msvc",
    feature = "mxc-internal"
))]
#[doc(hidden)]
pub use launcher::{
    InternalCompletion, InternalFailure, InternalOutput, InternalProtection, InternalStaging,
    run_internal,
};
pub use request::{NetworkPolicy, ProcessRequest};

// Microsoft @microsoft/mxc-sdk 1.1.0, package/bin/x64/wxc-exec.exe.
#[cfg(any(
    feature = "mxc-component",
    all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        feature = "mxc-internal"
    )
))]
const PINNED_EXECUTOR_SHA256: [u8; 32] = [
    0x6d, 0x46, 0x6c, 0x6b, 0x01, 0x09, 0xba, 0xb4, 0xbc, 0xac, 0xe6, 0x73, 0x8e, 0x11, 0xf8, 0x86,
    0xd8, 0x01, 0xea, 0x97, 0x73, 0x46, 0xdb, 0x49, 0x70, 0x74, 0x88, 0xfc, 0xbd, 0x3a, 0xfc, 0x8a,
];

// The Windows command-line limit of 32,767 UTF-16 units includes the NUL.
const MAX_LINE_UNITS: usize = 32_766;
// A command-line-only launch also has the Win32 module-name limit (MAX_PATH).
const MAX_MODULE_UNITS: usize = 259;

/// Encode one resolved native executable and literal arguments for MXC's
/// `process.commandLine`. The result is for conventional Windows argv
/// parsing, not `cmd.exe`, another shell, or a custom parser. This checks
/// syntax only; the caller must bind the executable to the approved request.
pub fn encode_command_line(executable: &str, args: &[&str]) -> io::Result<String> {
    let path: Vec<_> = executable
        .encode_utf16()
        .take(MAX_MODULE_UNITS + 1)
        .collect();
    // Accept only ordinary absolute drive paths. Do not ask MXC to search
    // PATH, resolve drive-relative names, or dispatch Windows script files.
    if path.len() > MAX_MODULE_UNITS
        || executable.starts_with('\\')
        || executable.contains('/')
        || !executable
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("exe"))
    {
        return Err(invalid("expected an absolute local .exe path for MXC"));
    }
    crate::path::absolute(&path)
        .map_err(|_| invalid("expected an absolute local .exe path for MXC"))?;

    // argv[0] has separate Windows parsing rules. The validated executable
    // cannot contain a quote or end in a backslash.
    let mut line = format!("\"{executable}\"");
    let mut units = path.len() + 2;
    for arg in args {
        let remaining = MAX_LINE_UNITS - units;
        if remaining < 3 || arg.encode_utf16().take(remaining - 2).count() > remaining - 3 {
            return Err(line_too_long());
        }
        if arg.contains('\0') {
            return Err(invalid("MXC argument contains a NUL"));
        }
        let start = line.len();
        line.push(' ');
        append_quoted(&mut line, arg);
        units += line[start..].encode_utf16().count();
        if units > MAX_LINE_UNITS {
            return Err(line_too_long());
        }
    }
    Ok(line)
}

fn append_quoted(line: &mut String, arg: &str) {
    line.push('"');
    let mut slashes = 0;
    for ch in arg.chars() {
        if ch == '\\' {
            slashes += 1;
            continue;
        }
        // Double the backslashes only before a quote. One additional
        // backslash turns an embedded quote into a literal character.
        let count = if ch == '"' { slashes * 2 + 1 } else { slashes };
        line.extend(std::iter::repeat_n('\\', count));
        line.push(ch);
        slashes = 0;
    }
    line.extend(std::iter::repeat_n('\\', slashes * 2));
    line.push('"');
}

fn line_too_long() -> io::Error {
    invalid("MXC command line exceeds the Windows UTF-16 limit")
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Program Files\nxa\示例.exe";

    #[test]
    fn quotes_executable_and_literal_arguments() {
        let line = encode_command_line(EXE, &["", "a b\tc", r#"a\"b"#, r"C:\a b\", "&|<>%PATH% 🗂"])
            .unwrap();
        assert_eq!(
            line,
            "\"C:\\Program Files\\nxa\\示例.exe\" \"\" \"a b\tc\" \"a\\\\\\\"b\" \"C:\\a b\\\\\" \"&|<>%PATH% 🗂\"",
        );
    }

    #[test]
    fn refuses_implicit_or_ambiguous_executables() {
        for executable in [
            "probe.exe",
            r"C:probe.exe",
            r"\tools\probe.exe",
            r"\\host\share\probe.exe",
            r"\\?\C:\tools\probe.exe",
            r"C:\tools\..\probe.exe",
            r"C:\tools\probe.exe:stream",
            r#"C:\tools\bad"name.exe"#,
            r"C:\tools\NUL.exe",
            r"C:\tools\probe.cmd",
            "C:\\tools\\nul\0.exe",
        ] {
            assert!(
                encode_command_line(executable, &[]).is_err(),
                "{executable:?}"
            );
        }
        let at_limit = format!(r"C:\a\{}.exe", "x".repeat(MAX_MODULE_UNITS - 9));
        assert!(encode_command_line(&at_limit, &[]).is_ok());
        let too_long = format!(r"C:\ab\{}.exe", "x".repeat(MAX_MODULE_UNITS - 9));
        assert!(encode_command_line(&too_long, &[]).is_err());
        assert!(encode_command_line(EXE, &["nul\0arg"]).is_err());
    }

    #[test]
    fn counts_utf16_and_quote_expansion_against_the_limit() {
        let budget = MAX_LINE_UNITS - EXE.encode_utf16().count() - 5;
        let arg = format!("{}{}", "🗂".repeat(budget / 2), "x".repeat(budget % 2));
        let line = encode_command_line(EXE, &[&arg]).unwrap();
        assert_eq!(line.encode_utf16().count(), MAX_LINE_UNITS);
        assert!(encode_command_line(EXE, &[&format!("{arg}x")]).is_err());
        assert!(encode_command_line(EXE, &[&arg, ""]).is_err());
        assert!(encode_command_line(EXE, &[&"\\".repeat(budget / 2 + 1)]).is_err());
    }

    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    #[test]
    fn round_trips_through_windows_argv_parser() {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

        struct NativeArgs(*mut *mut u16);

        impl Drop for NativeArgs {
            fn drop(&mut self) {
                // SAFETY: this is the single allocation returned by CommandLineToArgvW.
                unsafe { LocalFree(self.0.cast()) };
            }
        }

        let args = [
            "",
            "x y\tz",
            r#"""#,
            r"a\b\\",
            r#"\\\"after"#,
            "🗂",
            "%X% & >",
        ];
        let line = encode_command_line(EXE, &args).unwrap();
        let wide: Vec<_> = line.encode_utf16().chain([0]).collect();
        let mut count = 0;
        // SAFETY: wide is NUL-terminated and count is a valid out pointer.
        let native = NativeArgs(unsafe { CommandLineToArgvW(wide.as_ptr(), &mut count) });
        assert!(!native.0.is_null());
        assert_eq!(count as usize, args.len() + 1);
        // SAFETY: the successful call returned count valid NUL-terminated strings.
        let entries = unsafe { std::slice::from_raw_parts(native.0, count as usize) };
        for (&entry, expected) in entries.iter().zip(std::iter::once(EXE).chain(args)) {
            // SAFETY: read each string only through its terminating NUL.
            let parsed: Vec<_> = unsafe {
                (0..)
                    .map(|index| *entry.add(index))
                    .take_while(|&unit| unit != 0)
                    .collect()
            };
            assert_eq!(parsed, expected.encode_utf16().collect::<Vec<_>>());
        }
    }
}
