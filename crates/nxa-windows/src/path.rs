use std::io;

pub(crate) const MAX_PATH_UNITS: usize = 32_767;
pub(crate) const MAX_COMPONENT_UNITS: usize = 255;
// Each component consumes a directory or file handle for the whole operation.
const MAX_COMPONENTS: usize = 256;
const VERBATIM_PREFIX: &[u16] = &[92, 92, 63, 92]; // \\?\

pub(crate) fn absolute(path: &[u16]) -> io::Result<(u8, Vec<&[u16]>)> {
    if path.len() > MAX_PATH_UNITS {
        return Err(invalid());
    }
    let path = path.strip_prefix(VERBATIM_PREFIX).unwrap_or(path);
    let [drive, 58, separator, rest @ ..] = path else {
        return Err(invalid());
    };
    let drive = u8::try_from(*drive).map_err(|_| invalid())?;
    if !drive.is_ascii_alphabetic() || !is_separator(*separator) {
        return Err(invalid());
    }
    if rest.is_empty() {
        return Ok((drive.to_ascii_uppercase(), Vec::new()));
    }
    let rest = match rest.split_last() {
        Some((last, rest)) if is_separator(*last) => rest,
        _ => rest,
    };
    Ok((drive.to_ascii_uppercase(), relative(rest)?))
}

pub(crate) fn relative(path: &[u16]) -> io::Result<Vec<&[u16]>> {
    if path.len() > MAX_PATH_UNITS {
        return Err(invalid());
    }
    path.split(|unit| is_separator(*unit))
        .enumerate()
        .map(|(index, component)| {
            if index >= MAX_COMPONENTS || !valid_component(component) {
                return Err(invalid());
            }
            Ok(component)
        })
        .collect()
}

pub(crate) fn valid_component(component: &[u16]) -> bool {
    !component.is_empty()
        && component.len() <= MAX_COMPONENT_UNITS
        && !matches!(component.last(), Some(32 | 46))
        && !component.iter().any(|&unit| {
            matches!(
                u8::try_from(unit),
                Ok(0..=31 | b'"' | b'*' | b'/' | b':' | b'<' | b'>' | b'?' | b'\\' | b'|')
            )
        })
        && !is_reserved_device(component)
}

fn is_separator(unit: u16) -> bool {
    matches!(unit, 47 | 92) // / and \
}

fn is_reserved_device(component: &[u16]) -> bool {
    let mut stem = component
        .split(|unit| *unit == u16::from(b'.'))
        .next()
        .unwrap_or_default();
    // Win32 treats device names with extensions, and spaces before them,
    // as devices. Do not accept them even where an NT open might allow them.
    while let Some(rest) = stem.strip_suffix(&[u16::from(b' ')]) {
        stem = rest;
    }
    [
        b"CON".as_slice(),
        b"PRN",
        b"AUX",
        b"NUL",
        b"CONIN$",
        b"CONOUT$",
    ]
    .into_iter()
    .any(|name| eq_ascii(stem, name))
        || matches!(stem, [prefix @ .., 49..=57 | 0xb9 | 0xb2 | 0xb3]
            if eq_ascii(prefix, b"COM") || eq_ascii(prefix, b"LPT"))
}

fn eq_ascii(units: &[u16], ascii: &[u8]) -> bool {
    units.len() == ascii.len()
        && units.iter().zip(ascii).all(|(&unit, letter)| {
            u8::try_from(unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(letter))
        })
}

// Use a legal short name for each staging entry: NTFS does not need to
// create a second 8.3 alias that the caller could pick as its destination.
pub(crate) fn is_staging_name(name: &[u16]) -> bool {
    matches!(name, [prefix, digits @ .., dot, n, x, a]
        if digits.len() == 7
            && eq_ascii(&[*prefix], b"N")
            && digits.iter().all(|&c| u8::try_from(c).is_ok_and(|c| c.is_ascii_hexdigit()))
            && eq_ascii(&[*dot, *n, *x, *a], b".NXA"))
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "unsupported NTFS path syntax")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().collect()
    }

    #[test]
    fn accepts_local_drive_and_literal_relative_components() {
        for root in [
            r"c:\Work Space\甲\",
            r"\\?\C:\Work Space\甲",
            "C:/Work Space/甲",
        ] {
            let path = wide(root);
            let (drive, parts) = absolute(&path).unwrap();
            assert_eq!(drive, b'C');
            assert_eq!(parts, [wide("Work Space"), wide("甲")]);
        }
        assert!(absolute(&wide("C:\\")).unwrap().1.is_empty());
        assert!(relative(&wide(r"🗃️\source.rs")).is_ok());
    }

    #[test]
    fn recognizes_only_the_reserved_short_staging_name_shape() {
        for name in ["N012ABCD.NXA", "n012abcd.nxa"] {
            assert!(is_staging_name(&wide(name)), "{name}");
        }
        for name in [
            "N012ABCD.TXT",
            "N012ABCG.NXA",
            "N012ABC.NXA",
            ".nxa-write-test",
        ] {
            assert!(!is_staging_name(&wide(name)), "{name}");
        }
    }

    #[test]
    fn rejects_nonlocal_names_and_ambiguous_or_special_components() {
        for root in [
            r"\\host\share",
            r"\\?\UNC\host\share",
            r"\\.\C:\",
            r"\\?\GLOBALROOT\Device",
            r"C:relative",
            r"\rooted",
            "C:",
            r"C:\parent\..",
            r"C:\\parent",
        ] {
            assert!(absolute(&wide(root)).is_err(), "{root}");
        }
        for name in [
            "",
            ".",
            "..",
            r"folder\..\file",
            r"folder\.\file",
            r"folder\\file",
            r"\rooted",
            "C:foo",
            "file:stream",
            "file::$DATA",
            "file.",
            "file ",
            "foo\0bar",
            "aux.txt",
            "COM¹.x",
            "nul .txt",
            "CoNoUt$",
            "path?",
        ] {
            assert!(relative(&wide(name)).is_err(), "{name:?}");
        }
        assert!(relative(&wide(&"a".repeat(256))).is_err());
        assert!(relative(&wide(&format!("{}a", "a\\".repeat(MAX_COMPONENTS)))).is_err());
    }
}
