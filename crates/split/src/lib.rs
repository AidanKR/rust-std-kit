//! # stdkit-split
//!
//! Text splitting for retrieval (RAG) with only the Rust standard library, equal chunk for
//! chunk to the Python tools:
//!
//! * [`RecursiveSplitter`] (`RecursiveCharacterTextSplitter`, with [`Language`] presets),
//!   [`CharacterSplitter`] and [`token_split`] (`TokenTextSplitter`) from
//!   langchain-text-splitters 1.1.3.
//! * [`semchunk`]: semchunk 4.1.1's `chunk` (structure-aware, by token count).
//!
//! Lengths are chars (Python `len`) unless you pass a length function, such as a token count
//! from `stdkit-tokenizer`.
//!
//! ```
//! let text = "First paragraph.\n\nSecond paragraph, a bit longer than the first.";
//! let chunks = stdkit_split::RecursiveSplitter::new(40, 0).split(text);
//! assert_eq!(chunks, ["First paragraph.", "Second paragraph, a bit longer than the", "first."]);
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod langchain;
mod languages;
mod pyre;
mod semchunk;

pub use langchain::{token_split, CharacterSplitter, Common, KeepSeparator, RecursiveSplitter};
pub use languages::Language;
pub use semchunk::{semchunk, semchunk_offsets};

/// Python `str.isspace()` for one char.
pub(crate) fn pyspace(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python `str.strip()`.
pub(crate) fn py_strip(s: &str) -> &str {
    s.trim_matches(pyspace)
}

/// Python `len(s)`.
pub(crate) fn chars_len(s: &str) -> usize {
    s.chars().count()
}
