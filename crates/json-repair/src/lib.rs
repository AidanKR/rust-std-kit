//! # stdkit-json-repair
//!
//! Repairs the almost-JSON that language models write, using only the Rust
//! standard library (Python `json-repair`, npm `jsonrepair`).
//!
//! Handles: Markdown code fences and surrounding prose, `//` `/* */` `#`
//! comments, single and curly quotes, unquoted keys and values, Python and
//! JavaScript literals (`True`, `None`, `undefined`), trailing, doubled and
//! missing commas, truncated output (missing quotes and brackets), raw line
//! breaks inside strings, `"a" + "b"` concatenation, `...` placeholders.
//!
//! For text that is still streaming in, [`StreamParser`] / [`parse_partial`]
//! give the value so far under strict JSON rules (Python `partial-json-parser`,
//! npm `partial-json`).
//!
//! ```
//! use stdkit_json_repair::repair;
//! let llm = "Sure! Here it is:\n```json\n{name: 'kit', tags: ['a', 'b',], ok: True, // done\n";
//! assert_eq!(repair(llm).unwrap(), r#"{"name":"kit","tags":["a","b"],"ok":true}"#);
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod partial;
mod repair;

pub use partial::{parse_partial, PartialError, PartialOptions, StreamParser};

use std::fmt;

use stdkit_json::Value;

/// Why nothing could be recovered.
///
/// ```
/// use stdkit_json_repair::{repair_value, RepairError};
/// assert_eq!(repair_value("  "), Err(RepairError::Empty));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RepairError {
    /// The input has no content.
    Empty,
    /// Nesting deeper than 512 levels.
    TooDeep,
}

impl fmt::Display for RepairError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RepairError::Empty => "no JSON content found",
            RepairError::TooDeep => "nesting deeper than 512 levels",
        })
    }
}

impl std::error::Error for RepairError {}

/// Repairs `text` and returns compact, valid JSON.
///
/// ```
/// use stdkit_json_repair::repair;
/// assert_eq!(repair("{\"a\": 1, \"b\": [1, 2").unwrap(), r#"{"a":1,"b":[1,2]}"#);
/// assert_eq!(repair("[1 2 3,]").unwrap(), "[1,2,3]");
/// ```
pub fn repair(text: &str) -> Result<String, RepairError> {
    repair_value(text).map(|v| stdkit_json::to_string(&v))
}

/// Repairs `text` into a [`Value`].
///
/// Several top-level values in a row become an array. Text after the JSON is ignored.
///
/// ```
/// use stdkit_json_repair::repair_value;
/// let v = repair_value("The answer is {\"a\": 1} ok").unwrap();
/// assert_eq!(v["a"], 1);
/// let v = repair_value("{\"a\":1}{\"b\":2}").unwrap();
/// assert_eq!(v.to_string(), r#"[{"a":1},{"b":2}]"#);
/// ```
pub fn repair_value(text: &str) -> Result<Value, RepairError> {
    // Valid JSON is returned as is (also when its strings contain ``` or comment-like text).
    if let Ok(v) = stdkit_json::from_str(text) {
        return Ok(v);
    }
    let body = strip_fences(text);
    repair::Repairer::new(body).top()
}

/// Byte offset of the first ``` that starts a line (after optional spaces or tabs), as Markdown fences do.
fn find_fence(text: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = text[from..].find("```").map(|i| i + from) {
        let line_start = text[..i].rfind('\n').map_or(0, |n| n + 1);
        if text[line_start..i].bytes().all(|b| b == b' ' || b == b'\t') {
            return Some(i);
        }
        from = i + 3;
    }
    None
}

/// The content of the first Markdown code fence, when the JSON is inside one.
fn strip_fences(text: &str) -> &str {
    let Some(open) = find_fence(text) else { return text };
    // A fence after the JSON (`{...}\n```) is just trailing junk.
    if text[..open].contains(['{', '[']) {
        return &text[..open];
    }
    let after = &text[open + 3..];
    let body_start = after.find('\n').map_or(after.len(), |i| i + 1);
    let body = &after[body_start..];
    match find_fence(body) {
        Some(end) => &body[..end],
        None => body,
    }
}
