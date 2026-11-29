//! Hugging Face `tokenizer.json` (BPE models).

mod model;

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

use stdkit_json::Value;

use crate::normalize::nfc;
use crate::split::{split_qwen, QWEN_PATTERN};
use model::{byte_to_char, Bpe};

/// Why a `tokenizer.json` could not be used.
///
/// ```
/// use stdkit_tokenizer::{HfError, HfTokenizer};
/// let err = HfTokenizer::from_json_str(r#"{"model": {"type": "WordPiece"}}"#).unwrap_err();
/// assert!(matches!(err, HfError::Unsupported(_)));
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub enum HfError {
    /// The file could not be read.
    Io(std::io::Error),
    /// The file is not valid JSON, or a required field is missing.
    Format(String),
    /// A component this crate does not implement (named in the message).
    Unsupported(String),
}

impl fmt::Display for HfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HfError::Io(e) => write!(f, "cannot read tokenizer.json: {e}"),
            HfError::Format(m) => write!(f, "invalid tokenizer.json: {m}"),
            HfError::Unsupported(m) => write!(f, "unsupported tokenizer.json component: {m}"),
        }
    }
}

impl std::error::Error for HfError {}

fn fmt_err(m: &str) -> HfError {
    HfError::Format(m.to_string())
}

fn unsupported(v: &Value) -> HfError {
    HfError::Unsupported(v.to_string().chars().take(200).collect())
}

enum NormStep {
    Nfc,
    /// Prepend text to a non-empty string.
    Prepend(String),
    Replace(String, String),
}

enum PreTokenizer {
    None,
    /// Qwen's `Split` regex followed by `ByteLevel` (no prefix space, no regex).
    QwenByteLevel,
    /// `Metaspace` with `split: false`: spaces become `replacement`; `prepend_first` adds it at the start.
    Metaspace { replacement: char, prepend: Prepend },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Prepend {
    Always,
    First,
    Never,
}

struct Added {
    content: String,
    id: u32,
    rstrip: bool,
}

/// A Hugging Face tokenizer loaded from `tokenizer.json` (BPE models only).
///
/// Supported components (anything else is [`HfError::Unsupported`]): normalizers
/// `NFC`, `Prepend`, `Replace` (alone or in a `Sequence`); pre-tokenizers
/// Qwen-style `Split` + `ByteLevel`, `Metaspace` (`split: false`); model `BPE`
/// (byte-level or with `byte_fallback`); post-processors `ByteLevel` and
/// `TemplateProcessing` (single sequence); added tokens with `rstrip`.
///
/// ```no_run
/// use stdkit_tokenizer::HfTokenizer;
/// let tok = HfTokenizer::from_file("tokenizer.json")?;
/// println!("{} tokens", tok.count("Hello, world!"));
/// # Ok::<(), stdkit_tokenizer::HfError>(())
/// ```
pub struct HfTokenizer {
    normalizer: Vec<NormStep>,
    pre: PreTokenizer,
    model: Bpe,
    added: Vec<Added>,
    /// ids the post-processor adds before / after a single sequence
    template: (Vec<u32>, Vec<u32>),
}

impl HfTokenizer {
    /// Loads a `tokenizer.json` file.
    ///
    /// ```no_run
    /// let tok = stdkit_tokenizer::HfTokenizer::from_file("qwen/tokenizer.json")?;
    /// # Ok::<(), stdkit_tokenizer::HfError>(())
    /// ```
    pub fn from_file(path: impl AsRef<Path>) -> Result<HfTokenizer, HfError> {
        let text = std::fs::read_to_string(path).map_err(HfError::Io)?;
        HfTokenizer::from_json_str(&text)
    }

    /// Parses the contents of a `tokenizer.json`.
    ///
    /// ```
    /// use stdkit_tokenizer::HfTokenizer;
    /// let json = r#"{
    ///   "normalizer": null, "pre_tokenizer": null, "post_processor": null, "added_tokens": [],
    ///   "model": {"type": "BPE", "vocab": {"a": 0, "b": 1, "ab": 2}, "merges": ["a b"]}
    /// }"#;
    /// let tok = HfTokenizer::from_json_str(json).unwrap();
    /// assert_eq!(tok.encode("abab", false), [2, 2]);
    /// ```
    pub fn from_json_str(json: &str) -> Result<HfTokenizer, HfError> {
        let root = stdkit_json::from_str(json).map_err(|e| HfError::Format(e.to_string()))?;
        let normalizer = parse_normalizer(&root["normalizer"])?;
        let pre = parse_pre(&root["pre_tokenizer"])?;
        let model = parse_model(&root["model"])?;
        let mut added = Vec::new();
        for a in root["added_tokens"].as_array().map_or(&[][..], Vec::as_slice) {
            let flag = |k: &str| a[k].as_bool().unwrap_or(false);
            if flag("normalized") || flag("lstrip") || flag("single_word") {
                return Err(unsupported(a));
            }
            let content = a["content"].as_str().ok_or_else(|| fmt_err("added token without content"))?;
            let id = a["id"].as_u64().ok_or_else(|| fmt_err("added token without id"))? as u32;
            added.push(Added { content: content.to_string(), id, rstrip: flag("rstrip") });
        }
        let template = parse_post(&root["post_processor"])?;
        Ok(HfTokenizer { normalizer, pre, model, added, template })
    }

    /// Token ids (`tokenizer.encode(text, add_special_tokens=...).ids`).
    ///
    /// ```
    /// # use stdkit_tokenizer::HfTokenizer;
    /// # let tok = HfTokenizer::from_json_str(r#"{"model": {"type": "BPE", "vocab": {"a": 0}, "merges": []}}"#).unwrap();
    /// assert_eq!(tok.encode("aa", true), [0, 0]);
    /// ```
    pub fn encode(&self, text: &str, add_special_tokens: bool) -> Vec<u32> {
        let mut out = Vec::new();
        if add_special_tokens {
            out.extend(&self.template.0);
        }
        let mut first = true;
        for seg in self.split_added(text) {
            match seg {
                Seg::Added(id) => out.push(id),
                Seg::Text(t) => {
                    self.encode_text(t, first, &mut out);
                }
            }
            first = false;
        }
        if add_special_tokens {
            out.extend(&self.template.1);
        }
        out
    }

    /// Size of the model vocabulary (added tokens not counted unless also in it).
    ///
    /// ```
    /// # use stdkit_tokenizer::HfTokenizer;
    /// # let tok = HfTokenizer::from_json_str(r#"{"model": {"type": "BPE", "vocab": {"a": 0, "b": 1}, "merges": []}}"#).unwrap();
    /// assert_eq!(tok.vocab_size(), 2);
    /// ```
    pub fn vocab_size(&self) -> usize {
        self.model.vocab.len()
    }

    /// Number of tokens, without the post-processor's special tokens.
    ///
    /// ```
    /// # use stdkit_tokenizer::HfTokenizer;
    /// # let tok = HfTokenizer::from_json_str(r#"{"model": {"type": "BPE", "vocab": {"a": 0}, "merges": []}}"#).unwrap();
    /// assert_eq!(tok.count("aaa"), 3);
    /// ```
    pub fn count(&self, text: &str) -> usize {
        self.encode(text, false).len()
    }

    fn encode_text(&self, text: &str, first: bool, out: &mut Vec<u32>) {
        if text.is_empty() {
            return;
        }
        let mut s = text.to_string();
        for step in &self.normalizer {
            s = match step {
                NormStep::Nfc => nfc(&s, true),
                NormStep::Prepend(p) if !s.is_empty() => format!("{p}{s}"),
                NormStep::Prepend(_) => s,
                NormStep::Replace(from, to) => s.replace(from.as_str(), to),
            };
        }
        match &self.pre {
            PreTokenizer::None => self.model.encode_word(&s, out),
            PreTokenizer::Metaspace { replacement, prepend } => {
                let mut w: String = s.chars().map(|c| if c == ' ' { *replacement } else { c }).collect();
                let add = *prepend == Prepend::Always || (*prepend == Prepend::First && first);
                if add && !w.starts_with(*replacement) {
                    w.insert(0, *replacement);
                }
                self.model.encode_word(&w, out);
            }
            PreTokenizer::QwenByteLevel => {
                let table = byte_to_char();
                for piece in split_qwen(&s) {
                    let mapped: String = piece.bytes().map(|b| table[b as usize]).collect();
                    self.model.encode_word(&mapped, out);
                }
            }
        }
    }

    /// Splits on added tokens: leftmost match, longest on ties (HF uses Aho-Corasick leftmost-longest).
    fn split_added<'a>(&self, text: &'a str) -> Vec<Seg<'a>> {
        let mut segs = Vec::new();
        let mut rest = text;
        loop {
            let hit = self
                .added
                .iter()
                .filter_map(|a| rest.find(&a.content).map(|at| (at, std::cmp::Reverse(a.content.len()), a)))
                .min_by_key(|&(at, len, _)| (at, len));
            let Some((at, _, a)) = hit else {
                if !rest.is_empty() {
                    segs.push(Seg::Text(rest));
                }
                return segs;
            };
            if at > 0 {
                segs.push(Seg::Text(&rest[..at]));
            }
            segs.push(Seg::Added(a.id));
            rest = &rest[at + a.content.len()..];
            if a.rstrip {
                rest = rest.trim_start();
            }
        }
    }
}

impl fmt::Debug for HfTokenizer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HfTokenizer")
            .field("vocab", &self.model.vocab.len())
            .field("merges", &self.model.merges.len())
            .field("added_tokens", &self.added.len())
            .finish_non_exhaustive()
    }
}

enum Seg<'a> {
    Text(&'a str),
    Added(u32),
}

fn parse_normalizer(v: &Value) -> Result<Vec<NormStep>, HfError> {
    let one = |n: &Value| -> Result<NormStep, HfError> {
        match n["type"].as_str() {
            Some("NFC") => Ok(NormStep::Nfc),
            Some("Prepend") => Ok(NormStep::Prepend(n["prepend"].as_str().ok_or_else(|| unsupported(n))?.to_string())),
            Some("Replace") => {
                let from = n["pattern"]["String"].as_str().ok_or_else(|| unsupported(n))?;
                let to = n["content"].as_str().ok_or_else(|| unsupported(n))?;
                Ok(NormStep::Replace(from.to_string(), to.to_string()))
            }
            _ => Err(unsupported(n)),
        }
    };
    match v {
        Value::Null => Ok(Vec::new()),
        _ if v["type"] == "Sequence" => v["normalizers"].as_array().ok_or_else(|| unsupported(v))?.iter().map(one).collect(),
        _ => Ok(vec![one(v)?]),
    }
}

fn parse_pre(v: &Value) -> Result<PreTokenizer, HfError> {
    if v.is_null() {
        return Ok(PreTokenizer::None);
    }
    if v["type"] == "Sequence" {
        let parts = v["pretokenizers"].as_array().ok_or_else(|| unsupported(v))?;
        let split_ok = parts.len() == 2
            && parts[0]["type"] == "Split"
            && parts[0]["pattern"]["Regex"] == QWEN_PATTERN
            && parts[0]["behavior"] == "Isolated"
            && parts[0]["invert"] == false
            && parts[1]["type"] == "ByteLevel"
            && parts[1]["add_prefix_space"] == false
            && parts[1]["use_regex"] == false;
        return if split_ok { Ok(PreTokenizer::QwenByteLevel) } else { Err(unsupported(v)) };
    }
    if v["type"] == "Metaspace" && v["split"] == false {
        let replacement = v["replacement"].as_str().and_then(|s| s.chars().next()).ok_or_else(|| unsupported(v))?;
        let prepend = match v["prepend_scheme"].as_str() {
            Some("always") => Prepend::Always,
            Some("first") => Prepend::First,
            Some("never") => Prepend::Never,
            _ => return Err(unsupported(v)),
        };
        return Ok(PreTokenizer::Metaspace { replacement, prepend });
    }
    Err(unsupported(v))
}

fn parse_model(m: &Value) -> Result<Bpe, HfError> {
    if m["type"] != "BPE" {
        return Err(unsupported(m));
    }
    if !m["dropout"].is_null()
        || m["continuing_subword_prefix"].as_str().is_some_and(|s| !s.is_empty())
        || m["end_of_word_suffix"].as_str().is_some_and(|s| !s.is_empty())
    {
        return Err(unsupported(&Value::from("BPE with dropout or subword prefix/suffix")));
    }
    let vocab_v = m["vocab"].as_object().ok_or_else(|| fmt_err("model.vocab is not an object"))?;
    let mut vocab = HashMap::with_capacity(vocab_v.len());
    for (k, id) in vocab_v {
        vocab.insert(k.to_string(), id.as_u64().ok_or_else(|| fmt_err("vocab id is not an integer"))? as u32);
    }
    let mut merges = HashMap::new();
    for (rank, item) in m["merges"].as_array().map_or(&[][..], Vec::as_slice).iter().enumerate() {
        let (a, b) = match item {
            Value::String(s) => s.split_once(' ').ok_or_else(|| fmt_err("merge without a space"))?,
            Value::Array(p) if p.len() == 2 => (p[0].as_str().unwrap_or(""), p[1].as_str().unwrap_or("")),
            _ => return Err(fmt_err("merge is neither \"a b\" nor [a, b]")),
        };
        let (Some(&ia), Some(&ib), Some(&ij)) = (vocab.get(a), vocab.get(b), vocab.get(&format!("{a}{b}"))) else {
            continue; // HF rejects these; they cannot fire
        };
        merges.entry((ia, ib)).or_insert((rank as u32, ij));
    }
    let unk = match m["unk_token"].as_str() {
        Some(u) => Some(*vocab.get(u).ok_or_else(|| fmt_err("unk_token is not in the vocabulary"))?),
        None => None,
    };
    Ok(Bpe {
        vocab,
        merges,
        byte_fallback: m["byte_fallback"].as_bool().unwrap_or(false),
        unk,
        fuse_unk: m["fuse_unk"].as_bool().unwrap_or(false),
        ignore_merges: m["ignore_merges"].as_bool().unwrap_or(false),
    })
}

fn parse_post(v: &Value) -> Result<(Vec<u32>, Vec<u32>), HfError> {
    match v["type"].as_str() {
        None | Some("ByteLevel") => Ok((Vec::new(), Vec::new())),
        Some("TemplateProcessing") => {
            let items = v["single"].as_array().ok_or_else(|| unsupported(v))?;
            let (mut pre, mut post, mut seen_seq) = (Vec::new(), Vec::new(), false);
            for it in items {
                if it.get("Sequence").is_some() {
                    seen_seq = true;
                } else if let Some(name) = it["SpecialToken"]["id"].as_str() {
                    let ids = v["special_tokens"][name]["ids"].as_array().ok_or_else(|| unsupported(v))?;
                    let ids = ids.iter().filter_map(Value::as_u64).map(|i| i as u32);
                    if seen_seq { post.extend(ids) } else { pre.extend(ids) }
                } else {
                    return Err(unsupported(it));
                }
            }
            Ok((pre, post))
        }
        _ => Err(unsupported(v)),
    }
}
