//! # stdkit-yaml
//!
//! YAML 1.2 with only the Rust standard library.
//!
//! * [`Parser`] / [`parse_events`] — streaming spec-level [`Event`]s,
//!   checked against the official yaml-test-suite.
//! * [`load`] / [`load_all`] — [`Yaml`] values with YAML 1.2 core-schema
//!   resolution (Python `yaml.safe_load`; note PyYAML follows YAML 1.1).
//! * [`Schema::Yaml11`] — PyYAML-compatible YAML 1.1 resolution and `<<` merge keys.
//! * [`dump`] / [`dump_all`] — block-style output that YAML 1.2 and 1.1
//!   parsers read back as the same value (Python `yaml.safe_dump`).
//!
//! ```
//! use stdkit_yaml::parse_events;
//! let lines: Vec<String> = parse_events("a: [1, two]\n").unwrap()
//!     .iter().map(|e| e.to_test_event()).collect();
//! assert_eq!(lines, ["+STR", "+DOC", "+MAP", "=VAL :a", "+SEQ []", "=VAL :1", "=VAL :two", "-SEQ", "-MAP", "-DOC", "-STR"]);
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod emit;
mod error;
mod event;
mod fetch;
mod load;
mod parser;
mod scan;
mod scanner;
mod schema11;
mod value;

pub use emit::{dump, dump_all, dump_with, DumpOptions};
pub use error::{Error, Mark, Result};
pub use event::{Event, ScalarStyle};
pub use load::{load, load_all, load_all_with, LoadOptions, Schema};
pub use parser::{parse_events, Parser};
pub use value::Yaml;
