//! Tool-contract numeric defaults and caps shared by every adapter.
//!
//! These are dependency-free numbers only: JSON schema text, argument
//! validation, paging helpers, and image matching live in `nxa-tools`.
//! Operator-facing settings stay in `nxa-config` but use these values as
//! their defaults and maxima. Changing a value here changes the wire
//! contract, so values must stay in sync with the schema text.

/// Default read page offset in bytes.
pub const READ_DEFAULT_OFFSET: u64 = 0;
/// Default read page limit in bytes.
pub const READ_DEFAULT_LIMIT: usize = 8192;
/// Smallest accepted read page limit in bytes.
pub const READ_MIN_LIMIT: usize = 4;
/// Largest accepted read page limit in bytes.
pub const READ_MAX_LIMIT: usize = 16_384;
/// Read chunk size in bytes. Cancellation is observed between chunks.
pub const READ_CHUNK_BYTES: usize = 65_536;

/// Default and maximum per-file search bytes.
pub const SEARCH_FILE_BYTES: u64 = 1_048_576;
/// Maximum directory entries scanned during one search.
pub const SEARCH_SCAN_ENTRY_LIMIT: usize = 100_000;
/// Maximum total bytes read during one search.
pub const SEARCH_TOTAL_READ_BYTES: u64 = 268_435_456;
/// Default and maximum directory listing entries.
pub const LIST_ENTRY_LIMIT: usize = 10_000;

/// Maximum image preview bytes.
pub const IMAGE_MAX_BYTES: u64 = 4_194_304;
/// Maximum browse results returned.
pub const BROWSE_RESULT_LIMIT: usize = 80;
/// Maximum entries scanned during a browse.
pub const BROWSE_SCAN_LIMIT: usize = 4_096;
/// Maximum directory or raw-path text length in bytes.
pub const MAX_PATH_LEN: usize = 4_096;
/// Maximum browse query text length in bytes.
pub const MAX_QUERY_LEN: usize = 256;

/// Per-stream `host_exec` output bound in bytes.
pub const HOST_EXEC_OUTPUT_LIMIT: usize = 65_536;
/// Tool output and worker response content ceiling in bytes.
pub const MAX_TOOL_OUTPUT_BYTES: usize = 262_144;
