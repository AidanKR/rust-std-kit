//! # stdkit-fuzzy
//!
//! Fuzzy string matching with only the Rust standard library.
//!
//! * Edit distances on Unicode chars: [`levenshtein`], [`indel`], [`lcs_seq`], [`hamming`],
//!   [`osa`], [`damerau_levenshtein`], [`jaro`], [`jaro_winkler`], [`normalized_similarity`]
//!   (Python `rapidfuzz.distance`).
//! * Scores 0–100 equal to Python `rapidfuzz.fuzz`: [`ratio`], [`partial_ratio`],
//!   [`token_sort_ratio`], [`token_set_ratio`], [`wratio`] and the rest; best matches with
//!   [`extract`] / [`extract_one`] (`rapidfuzz.process`).
//! * [`fuse_search`]: approximate search over a list, equal to npm `fuse.js` scores and order.
//!
//! ```
//! let commands = ["git commit", "git checkout", "cargo check", "cargo clippy"];
//! let best = stdkit_fuzzy::extract_one("cargo clipy", &commands).unwrap();
//! assert_eq!(commands[best.index], "cargo clippy");
//! assert_eq!(stdkit_fuzzy::levenshtein("clipy", "clippy"), 1);
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod alnum;
mod bits;
mod distance;
mod fuse;
mod fuzz;
mod hangul;
mod process;
mod transpose;

pub use distance::{
    damerau_levenshtein, hamming, indel, jaro, jaro_winkler, lcs_seq, levenshtein, levenshtein_weighted, normalized_similarity, osa, Metric,
};
pub use fuse::{fuse_search, FuseHit, FuseOptions};
pub use hangul::jamo;
pub use fuzz::{
    partial_ratio, partial_token_ratio, partial_token_set_ratio, partial_token_sort_ratio, qratio, ratio, token_ratio, token_set_ratio,
    token_sort_ratio, wratio,
};
pub use process::{default_process, extract, extract_one, extract_with, ExtractOptions, Scored, Scorer};
