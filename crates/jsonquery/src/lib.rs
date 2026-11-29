//! # stdkit-jsonquery
//!
//! Query JSON with only the Rust standard library, on [`stdkit_json::Value`]:
//!
//! * [`JsonPath`] / [`jsonpath`]: RFC 9535 JSONPath, including filters, the `length`,
//!   `count`, `match`, `search` and `value` functions (I-Regexp, RFC 9485) and normalized
//!   paths (Python `jsonpath-rfc9535`, `python-jsonpath`; npm `jsonpath-plus`).
//! * [`JmesPath`] / [`jmespath`]: JMESPath as Python `jmespath` 1.1.0 evaluates it.
//!
//! ```
//! let doc = stdkit_json::from_str(r#"{"items":[{"id":1,"tags":["a"]},{"id":2,"tags":[]}]}"#).unwrap();
//! let ids = stdkit_jsonquery::jsonpath(&doc, "$.items[?length(@.tags) > 0].id").unwrap();
//! assert_eq!(ids, [&stdkit_json::Value::from(1)]);
//! let n = stdkit_jsonquery::jmespath(&doc, "length(items[?length(tags) > `0`])").unwrap();
//! assert_eq!(n, stdkit_json::Value::from(1));
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod cmp;
mod jmespath;
mod jsonpath;

pub use jmespath::{jmespath, Error as JmesPathError, ErrorKind as JmesPathErrorKind, JmesPath};
pub use jsonpath::{jsonpath, Error as JsonPathError, JsonPath};
