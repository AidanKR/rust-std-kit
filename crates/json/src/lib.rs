//! # stdkit-json
//!
//! JSON parsing and serialization with only the Rust standard library —
//! the counterpart of Go's `encoding/json` and Python's `json`.
//!
//! * [`from_str`] / [`from_slice`] — parse (Python `json.loads`), strict RFC 8259.
//! * [`to_string`], [`to_string_pretty`], [`to_string_with`] — serialize
//!   (Python `json.dumps`; [`SerializeOptions`] mirrors its arguments and
//!   floats print like Python `repr`).
//! * [`ToJson`] / [`FromJson`] with [`encode`] / [`decode`] — typed conversion
//!   (Go `Marshal` / `Unmarshal`), implemented by hand since there is no derive.
//!
//! ```
//! use stdkit_json::{from_str, to_string_with, SerializeOptions};
//! let v = from_str(r#"{"name": "kit", "ver": [1, 0], "pi": 3.14}"#).unwrap();
//! assert_eq!(v["ver"][0], 1);
//! assert_eq!(to_string_with(&v, &SerializeOptions::default()),
//!            r#"{"name": "kit", "ver": [1, 0], "pi": 3.14}"#);
//! ```
//!
//! ## Differences from Python `json`
//!
//! * `NaN`, `Infinity`, `-Infinity` are rejected when parsing (Python accepts them).
//!   A non-finite `f64` cannot be stored in a [`Number`].
//! * Numbers overflowing `f64` (`1e400`) are an error (Python gives `inf`).
//! * Integers outside `i64`/`u64` become `f64` (Python keeps an exact big int).
//! * Lone surrogate escapes (`"\ud800"`) are an error — Rust strings must be valid Unicode.
//! * Nesting is limited to [`ParseOptions::max_depth`] (default 512).
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod convert;
mod error;
pub mod map;
mod number;
mod parse;
mod ser;
mod value;

pub use convert::{decode, encode, expect_object, FromJson, ToJson};
pub use error::{Error, ErrorKind, Result};
pub use map::Map;
pub use number::Number;
pub use parse::{from_slice, from_str, from_str_with, ParseOptions};
pub use ser::{to_string, to_string_pretty, to_string_with, to_writer_with, SerializeOptions};
pub use value::Value;
