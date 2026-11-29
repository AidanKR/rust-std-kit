//! # stdkit-yaml
//!
//! YAML 1.2 with only the Rust standard library.
//!
//! Stage 1 (this release): a streaming [`Parser`] producing spec-level
//! [`Event`]s, checked against the official yaml-test-suite.
//!
//! ```
//! use stdkit_yaml::parse_events;
//! let lines: Vec<String> = parse_events("a: [1, two]\n").unwrap()
//!     .iter().map(|e| e.to_test_event()).collect();
//! assert_eq!(lines, ["+STR", "+DOC", "+MAP", "=VAL :a", "+SEQ []", "=VAL :1", "=VAL :two", "-SEQ", "-MAP", "-DOC", "-STR"]);
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod error;
mod event;
mod fetch;
mod parser;
mod scan;
mod scanner;

pub use error::{Error, Mark, Result};
pub use event::{Event, ScalarStyle};
pub use parser::{parse_events, Parser};
