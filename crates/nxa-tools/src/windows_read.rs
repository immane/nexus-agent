//! Windows read/list schemas and bounded UTF-8 paging.
//!
//! Match the wire contract in `fs.rs` without putting the Unix backend on
//! the Windows paging implementation.

use std::io::{Read, Seek, SeekFrom};

use nxa_core::{AgentError, ErrorCategory, RetryGuidance, ToolContext};

pub const HOST_READ_TOOL: &str = "host_read";
pub const HOST_LIST_TOOL: &str = "host_list";

/// Closed input schema for bounded, zero-based byte pages (not line offsets).
/// The runtime schema subset has no `integer` type; `read_page` enforces it.
pub const READ_SCHEMA: &str = r#"{"type":"object","properties":{"path":{"type":"string"},"offset":{"type":"number","minimum":0,"maximum":9223372036854775807},"limit":{"type":"number","minimum":4,"maximum":16384}},"required":["path"],"additionalProperties":false}"#;
pub const LIST_SCHEMA: &str = r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}"#;

/// Validates the Windows read arguments against the read wire contract.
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
        None => 0,
    };
    let limit = match object.get("limit") {
        Some(value) => usize::try_from(nonnegative_integer(value)?).ok()?,
        None => 8192,
    };
    (offset <= i64::MAX as u64 && (4..=16384).contains(&limit)).then_some((offset, limit))
}

const READ_CHUNK_BYTES: usize = 65_536;

fn error(category: ErrorCategory, message: &'static str) -> AgentError {
    AgentError::new(category, message, RetryGuidance::DoNotRetry)
        .expect("static safe read message builds")
}

pub(crate) fn read_text_page(
    mut file: impl Read + Seek,
    offset: u64,
    limit: usize,
    context: &ToolContext,
) -> Result<(String, bool), AgentError> {
    // Reserve the largest continuation header before consuming any bytes.
    let header_bytes = format!("[more; next_offset={}]\n", offset + limit as u64).len();
    let capacity = limit.min(context.output_budget_bytes().saturating_sub(header_bytes));
    if capacity < 4 {
        return Err(error(
            ErrorCategory::ResourceLimit,
            "read output budget is too small",
        ));
    }
    file.seek(SeekFrom::Start(offset))
        .map_err(|_| error(ErrorCategory::ToolFailure, "file cannot be read"))?;
    // One probe byte establishes more without invalidating the source prefix.
    let mut limited = file.take(capacity as u64 + 1);
    let mut bytes = Vec::new();
    let mut chunk = [0u8; READ_CHUNK_BYTES];
    loop {
        context.check_active()?;
        match limited.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => bytes.extend_from_slice(&chunk[..read]),
            Err(_) => return Err(error(ErrorCategory::ToolFailure, "file cannot be read")),
        }
    }
    let more = bytes.len() > capacity;
    bytes.truncate(capacity);
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) if more && error.utf8_error().error_len().is_none() => {
            // Keep the valid prefix when only our deliberate cut is invalid.
            let end = error.utf8_error().valid_up_to();
            let mut bytes = error.into_bytes();
            bytes.truncate(end);
            String::from_utf8(bytes).expect("validated UTF-8 prefix")
        }
        Err(_) => return Err(error(ErrorCategory::InvalidInput, "file is not valid text")),
    };
    context.check_active()?;
    if more {
        let next = offset + text.len() as u64;
        Ok((format!("[more; next_offset={next}]\n{text}"), true))
    } else {
        Ok((text, false))
    }
}
