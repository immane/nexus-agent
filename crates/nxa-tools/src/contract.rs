//! Shared tool wire contract: schemas, argument validation, paging helpers,
//! and image matching. Numeric defaults live in [`nxa_core::tool_contract`].
//!
//! Unix and Windows adapters re-export these items so both platforms expose
//! one identical contract.

use std::path::Path;

use nxa_core::{READ_DEFAULT_LIMIT, READ_DEFAULT_OFFSET, READ_MAX_LIMIT, READ_MIN_LIMIT};

pub(crate) use nxa_core::{
    BROWSE_RESULT_LIMIT, BROWSE_SCAN_LIMIT, IMAGE_MAX_BYTES, MAX_PATH_LEN, MAX_QUERY_LEN,
    READ_CHUNK_BYTES,
};

/// Marker appended when one search-wide budget stops otherwise unfinished work.
pub(crate) const SEARCH_SCAN_BUDGET_STOP: &str = "[search stopped: scan budget reached]\n";
/// Marker appended when the search-wide read budget stops otherwise unfinished work.
pub(crate) const SEARCH_READ_BUDGET_STOP: &str = "[search stopped: read budget reached]\n";

/// Closed input schema for bounded, zero-based byte pages (not line offsets).
/// The runtime schema subset has no `integer` type; `read_page` enforces it.
pub const READ_SCHEMA: &str = r#"{"type":"object","properties":{"path":{"type":"string"},"offset":{"type":"number","minimum":0,"maximum":9223372036854775807},"limit":{"type":"number","minimum":4,"maximum":16384}},"required":["path"],"additionalProperties":false}"#;
/// Closed input schema for directory listing.
pub const LIST_SCHEMA: &str = r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}"#;
/// Closed input schema for recursive text search.
pub const SEARCH_SCHEMA: &str = r#"{"type":"object","properties":{"path":{"type":"string"},"query":{"type":"string"}},"required":["path","query"],"additionalProperties":false}"#;

/// Shared closed validation for host adapters and the container wire protocol.
pub fn valid_read_arguments(value: &serde_json::Value) -> bool {
    read_page(value).is_some()
}

fn nonnegative_integer(value: &serde_json::Value) -> Option<u64> {
    if let Some(integer) = value.as_u64() {
        return Some(integer);
    }
    let number = value.as_f64()?;
    // i64::MAX rounds up to 2^63 as f64; an exclusive bound avoids
    // accepting an out-of-range float through a saturating cast.
    ((0.0..9_223_372_036_854_775_808.0).contains(&number) && number.fract() == 0.0)
        .then_some(number as u64)
}

pub(crate) fn read_page(value: &serde_json::Value) -> Option<(u64, usize)> {
    let object = value.as_object()?;
    if !object.get("path")?.is_string()
        || object
            .keys()
            .any(|key| !matches!(key.as_str(), "path" | "offset" | "limit"))
    {
        return None;
    }
    let offset = match object.get("offset") {
        Some(value) => nonnegative_integer(value)?,
        None => READ_DEFAULT_OFFSET,
    };
    let limit = match object.get("limit") {
        Some(value) => usize::try_from(nonnegative_integer(value)?).ok()?,
        None => READ_DEFAULT_LIMIT,
    };
    (offset <= i64::MAX as u64 && (READ_MIN_LIMIT..=READ_MAX_LIMIT).contains(&limit))
        .then_some((offset, limit))
}

/// Reserves the largest possible continuation header before any bytes are
/// read, then caps the page by the remaining effective output budget.
/// Returns `None` when the reserved capacity falls below the minimum page.
pub(crate) fn read_page_capacity(offset: u64, limit: usize, budget: usize) -> Option<usize> {
    let header_bytes = continuation_header_len(offset, limit);
    let capacity = limit.min(budget.saturating_sub(header_bytes));
    (capacity >= READ_MIN_LIMIT).then_some(capacity)
}

fn continuation_header_len(offset: u64, limit: usize) -> usize {
    format!("[more; next_offset={}]\n", offset + limit as u64).len()
}

/// Keeps the valid UTF-8 prefix when the only invalidity is our deliberate
/// cut; returns `None` for genuinely invalid source bytes.
pub(crate) fn utf8_prefix(bytes: Vec<u8>, truncated: bool) -> Option<String> {
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(error) if truncated && error.utf8_error().error_len().is_none() => {
            let end = error.utf8_error().valid_up_to();
            let mut bytes = error.into_bytes();
            bytes.truncate(end);
            String::from_utf8(bytes).ok()
        }
        Err(_) => None,
    }
}

/// Renders a truncated page preceded by its continuation cursor.
pub(crate) fn continuation_page(offset: u64, text: &str) -> String {
    format!("[more; next_offset={}]\n{text}", offset + text.len() as u64)
}

/// Returns the lowercased extension when it names a supported preview image.
pub(crate) fn image_extension(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp" | "svg").then_some(extension)
}

/// Checks image magic bytes for an extension accepted by [`image_extension`].
pub(crate) fn image_matches(extension: &str, bytes: &[u8]) -> bool {
    match extension {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "svg" => std::str::from_utf8(bytes).is_ok_and(|text| {
            let text = text.trim_start_matches('\u{feff}').trim_start();
            text.starts_with('<') && text.contains("<svg")
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_and_windows_re_export_one_schema_set() {
        assert_eq!(crate::fs::READ_SCHEMA, READ_SCHEMA);
        assert_eq!(crate::fs::LIST_SCHEMA, LIST_SCHEMA);
        assert_eq!(crate::fs::SEARCH_SCHEMA, SEARCH_SCHEMA);
        #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
        {
            assert_eq!(crate::windows_read::READ_SCHEMA, READ_SCHEMA);
            assert_eq!(crate::windows_read::LIST_SCHEMA, LIST_SCHEMA);
        }
    }
}
