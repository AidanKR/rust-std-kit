//! The OpenAI encodings and tiktoken's model-name table.

use crate::split::{split_cl100k, split_o200k};

/// An OpenAI encoding supported by [`Tiktoken`].
///
/// ```
/// use stdkit_tokenizer::Encoding;
/// assert_eq!(Encoding::from_name("o200k_base"), Some(Encoding::O200kBase));
/// assert_eq!(Encoding::O200kBase.name(), "o200k_base");
/// assert_eq!(Encoding::from_name("p50k_base"), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Encoding {
    /// GPT-4o, GPT-4.1, GPT-5, o1/o3/o4 family.
    O200kBase,
    /// GPT-4, GPT-3.5-turbo, text-embedding-3.
    Cl100kBase,
}

impl Encoding {
    /// tiktoken's name for the encoding.
    ///
    /// ```
    /// assert_eq!(stdkit_tokenizer::Encoding::Cl100kBase.name(), "cl100k_base");
    /// ```
    pub fn name(self) -> &'static str {
        match self {
            Encoding::O200kBase => "o200k_base",
            Encoding::Cl100kBase => "cl100k_base",
        }
    }

    /// Looks up an encoding by tiktoken name.
    ///
    /// ```
    /// assert!(stdkit_tokenizer::Encoding::from_name("cl100k_base").is_some());
    /// ```
    pub fn from_name(name: &str) -> Option<Encoding> {
        match name {
            "o200k_base" => Some(Encoding::O200kBase),
            "cl100k_base" => Some(Encoding::Cl100kBase),
            _ => None,
        }
    }

    /// The encoding tiktoken 0.14.0 uses for `model` (`tiktoken.encoding_name_for_model`).
    /// `None` for unknown models and for models on encodings this crate does not implement.
    ///
    /// ```
    /// use stdkit_tokenizer::Encoding;
    /// assert_eq!(Encoding::for_model("gpt-4o-mini"), Some(Encoding::O200kBase));
    /// assert_eq!(Encoding::for_model("gpt-4"), Some(Encoding::Cl100kBase));
    /// assert_eq!(Encoding::for_model("davinci"), None); // r50k_base
    /// assert_eq!(Encoding::for_model("claude-opus-5-5"), None);
    /// ```
    pub fn for_model(model: &str) -> Option<Encoding> {
        Encoding::from_name(model_encoding_name(model)?)
    }

    /// Special tokens and their ids (tiktoken 0.14.0 values).
    ///
    /// ```
    /// let s = stdkit_tokenizer::Encoding::O200kBase.special_tokens();
    /// assert!(s.contains(&("<|endoftext|>", 199999)));
    /// ```
    pub fn special_tokens(self) -> &'static [(&'static str, u32)] {
        match self {
            Encoding::O200kBase => &[("<|endoftext|>", 199999), ("<|endofprompt|>", 200018)],
            Encoding::Cl100kBase => &[
                ("<|endoftext|>", 100257),
                ("<|fim_prefix|>", 100258),
                ("<|fim_middle|>", 100259),
                ("<|fim_suffix|>", 100260),
                ("<|endofprompt|>", 100276),
            ],
        }
    }

    /// The pre-tokenizer: how text is cut into pieces before byte-pair merging.
    ///
    /// ```
    /// use stdkit_tokenizer::Encoding;
    /// assert_eq!(Encoding::Cl100kBase.split("I'm here!"), ["I", "'m", " here", "!"]);
    /// ```
    pub fn split(self, text: &str) -> Vec<&str> {
        match self {
            Encoding::O200kBase => split_o200k(text),
            Encoding::Cl100kBase => split_cl100k(text),
        }
    }
}

/// tiktoken's `encoding_name_for_model`, including encodings not implemented here.
pub(crate) fn model_encoding_name(model: &str) -> Option<&'static str> {
    use crate::models::{EXACT, PREFIX};
    if let Some((_, e)) = EXACT.iter().find(|(m, _)| *m == model) {
        return Some(e);
    }
    PREFIX.iter().find(|(p, _)| model.starts_with(p)).map(|(_, e)| *e)
}
