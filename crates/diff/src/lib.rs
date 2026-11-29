//! # stdkit-diff
//!
//! Line diffs and patches with only the Rust standard library (GNU `diff -u` / `patch`,
//! `git diff` / `git apply`, npm `diff`, Python `unidiff`).
//!
//! * [`diff`] / [`unified_diff`]: shortest line diff (Myers) as a unified diff.
//! * [`parse`]: unified diffs, including multi-file `git diff` output and the looser diffs
//!   language models write (wrong hunk counts, `@@ @@` without numbers, surrounding prose).
//! * [`apply`] / [`apply_file`]: exact first; then tolerant of wrong line numbers,
//!   whitespace differences, wrong or missing context lines. A hunk that fits more than one
//!   place equally well is rejected, not guessed.
//!
//! ```
//! let old = "fn main() {\n    println!(\"hi\");\n}\n";
//! // An LLM-style diff: no line numbers, context indented differently.
//! let patch = "@@ @@\n fn main() {\n-  println!(\"hi\");\n+    println!(\"hello\");\n }\n";
//! let new = stdkit_diff::apply(old, patch).unwrap();
//! assert_eq!(new, "fn main() {\n    println!(\"hello\");\n}\n");
//! assert_eq!(stdkit_diff::apply(old, &stdkit_diff::diff(old, &new)).unwrap(), new);
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod align;
mod apply;
mod myers;
mod parse;
mod unified;

pub use apply::{apply_file, Applied, ApplyError, ApplyOptions, HunkReport, Match, Reject};
pub use parse::{parse, FilePatch, Hunk, HunkLine, LineKind, ParseError};
pub use unified::{diff, unified_diff, DiffOptions};

use std::fmt;

/// Lines without their `\n`, and whether the text ends with `\n`.
pub(crate) fn split_lines(s: &str) -> (Vec<&str>, bool) {
    if s.is_empty() {
        return (Vec::new(), true);
    }
    let nl = s.ends_with('\n');
    let body = if nl { &s[..s.len() - 1] } else { s };
    (body.split('\n').collect(), nl)
}

/// Why [`apply`] failed.
///
/// ```
/// let e = stdkit_diff::apply("a\n", "@@ -1 +1 @@\n-x\n+y\n").unwrap_err();
/// assert_eq!(e.to_string(), "hunk 1: old lines not found");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The text has no hunk.
    Parse(ParseError),
    /// The diff changes more than one file; use [`parse`] and [`apply_file`].
    MultipleFiles(usize),
    /// A hunk could not be applied.
    Apply(ApplyError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Parse(e) => e.fmt(f),
            Error::MultipleFiles(n) => write!(f, "the diff changes {n} files"),
            Error::Apply(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// Applies a one-file unified diff to `original` with the default (tolerant) settings.
///
/// ```
/// assert_eq!(stdkit_diff::apply("a\nb\nc\n", "@@ -2 +2 @@\n-b\n+B\n").unwrap(), "a\nB\nc\n");
/// ```
pub fn apply(original: &str, patch: &str) -> Result<String, Error> {
    let files = parse(patch).map_err(Error::Parse)?;
    let with_hunks: Vec<&FilePatch> = files.iter().filter(|f| !f.hunks.is_empty()).collect();
    match with_hunks.as_slice() {
        [f] => apply_file(original, f, &ApplyOptions::default()).map(|a| a.text).map_err(Error::Apply),
        _ => Err(Error::MultipleFiles(with_hunks.len())),
    }
}
