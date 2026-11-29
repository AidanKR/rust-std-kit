//! # stdkit-html
//!
//! HTML parsing and HTML → Markdown with only the Rust standard library.
//!
//! ```
//! let doc = stdkit_html::parse("<p>Hello <b>world</b>");
//! assert_eq!(doc.text_content(doc.root()), "Hello world");
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod dom;
mod entities;
mod markdown;
mod tokenizer;
mod tree;

pub use dom::{Document, NodeId, NodeKind};
pub use markdown::to_markdown;
pub use tree::parse;
