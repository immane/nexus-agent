//! Cross-platform tool wire contract surface.
//!
//! `nxa_tools::fs` is the Unix module on Unix and the Windows re-export
//! module on Windows; both expose the same schema constants.

use nxa_tools::fs::{LIST_SCHEMA, READ_SCHEMA, SEARCH_SCHEMA};

#[test]
fn platform_read_list_search_schemas_are_shared_constants() {
    let read = format!(
        r#"{{"type":"object","properties":{{"path":{{"type":"string"}},"offset":{{"type":"number","minimum":0,"maximum":9223372036854775807}},"limit":{{"type":"number","minimum":{},"maximum":{}}}}},"required":["path"],"additionalProperties":false}}"#,
        nxa_core::READ_MIN_LIMIT,
        nxa_core::READ_MAX_LIMIT
    );
    assert_eq!(READ_SCHEMA, read);
    assert_eq!(
        LIST_SCHEMA,
        r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}"#
    );
    assert_eq!(
        SEARCH_SCHEMA,
        r#"{"type":"object","properties":{"path":{"type":"string"},"query":{"type":"string"}},"required":["path","query"],"additionalProperties":false}"#
    );
}
