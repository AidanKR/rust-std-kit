//! # stdkit-tokenizer
//!
//! Token counting for language-model tokenizers, using only the Rust standard
//! library (Python `tiktoken` / Hugging Face `tokenizers`).
//!
//! * [`Tiktoken`] with [`Encoding`]: OpenAI `o200k_base` and `cl100k_base`,
//!   loaded from the `.tiktoken` files OpenAI publishes. The split regexes are
//!   hand-written matchers; the Unicode category table follows
//!   [`UNICODE_VERSION`].
//! * [`HfTokenizer`]: Hugging Face `tokenizer.json` BPE models (Qwen-style
//!   byte-level, Mistral/Phi-style `byte_fallback`), with Unicode NFC.
//!
//! Vocabulary files are not bundled. Claude models have no published local
//! tokenizer; use Anthropic's token counting API for them.
//!
//! ```
//! use stdkit_tokenizer::{Encoding, Tiktoken};
//! assert_eq!(Encoding::for_model("gpt-4o"), Some(Encoding::O200kBase));
//! let pieces = Encoding::O200kBase.split("Hello, world!");
//! assert_eq!(pieces, ["Hello", ",", " world", "!"]);
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod auto;
mod bpe;
mod encoding;
mod hf;
mod merge;
mod models;
mod normalize;
mod sha256;
mod split;

pub use auto::{cache_dirs, count, for_model};
pub use bpe::{Encoding, LoadError, Tiktoken};
pub use hf::{HfError, HfTokenizer};

/// Unicode version of the general-category table used by the split patterns.
///
/// ```
/// assert_eq!(stdkit_tokenizer::UNICODE_VERSION, "15.0.0");
/// ```
pub const UNICODE_VERSION: &str = split::UNICODE_VERSION;
