//! Windows read/list schemas and bounded UTF-8 paging.
//!
//! Match the wire contract in `fs.rs` without putting the Unix backend on
//! the Windows paging implementation.

use std::io::{Read, Seek, SeekFrom};

use nxa_core::{AgentError, ErrorCategory, RetryGuidance, ToolContext};

use crate::contract::{READ_CHUNK_BYTES, continuation_page, read_page_capacity, utf8_prefix};

pub(crate) use crate::contract::read_page;
pub use crate::contract::{LIST_SCHEMA, READ_SCHEMA, SEARCH_SCHEMA, valid_read_arguments};

pub const HOST_READ_TOOL: &str = "host_read";
pub const HOST_LIST_TOOL: &str = "host_list";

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
    let Some(capacity) = read_page_capacity(offset, limit, context.output_budget_bytes()) else {
        return Err(error(
            ErrorCategory::ResourceLimit,
            "read output budget is too small",
        ));
    };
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
    let Some(text) = utf8_prefix(bytes, more) else {
        return Err(error(ErrorCategory::InvalidInput, "file is not valid text"));
    };
    context.check_active()?;
    if more {
        Ok((continuation_page(offset, &text), true))
    } else {
        Ok((text, false))
    }
}
