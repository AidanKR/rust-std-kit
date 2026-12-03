//! langchain-text-splitters 1.1.3's `CharacterTextSplitter`, `RecursiveCharacterTextSplitter`
//! (with language presets) and `TokenTextSplitter`, rule for rule (MIT License).

use stdkit_tokenizer::Tiktoken;

use crate::languages::Language;
use crate::pyre::{escape, Regex};
use crate::{chars_len, py_strip};

/// Where a kept separator goes (langchain `keep_separator`).
///
/// ```
/// assert_ne!(stdkit_split::KeepSeparator::Start, stdkit_split::KeepSeparator::End);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepSeparator {
    /// Dropped (`False`).
    No,
    /// At the start of the following piece (`True` / `"start"`).
    Start,
    /// At the end of the preceding piece (`"end"`).
    End,
}

/// Settings shared by the splitters (langchain `TextSplitter`).
pub struct Common<'a> {
    chunk_size: usize,
    chunk_overlap: usize,
    length: Box<dyn Fn(&str) -> usize + 'a>,
    keep: KeepSeparator,
    strip: bool,
}

impl Common<'_> {
    fn join(&self, docs: &[&str], sep: &str) -> Option<String> {
        let text = docs.join(sep);
        let text = if self.strip { py_strip(&text).to_string() } else { text };
        (!text.is_empty()).then_some(text)
    }

    /// langchain `_merge_splits`.
    fn merge(&self, splits: &[String], sep: &str) -> Vec<String> {
        let sep_len = (self.length)(sep) as i64;
        let (size, overlap) = (self.chunk_size as i64, self.chunk_overlap as i64);
        let mut docs = Vec::new();
        let mut current: std::collections::VecDeque<&str> = std::collections::VecDeque::new();
        let mut total: i64 = 0;
        for d in splits {
            let len = (self.length)(d) as i64;
            let extra = |cur: &std::collections::VecDeque<&str>| if cur.is_empty() { 0 } else { sep_len };
            if total + len + extra(&current) > size && !current.is_empty() {
                if let Some(doc) = self.join(current.make_contiguous(), sep) {
                    docs.push(doc);
                }
                while total > overlap || (total + len + extra(&current) > size && total > 0) {
                    total -= (self.length)(current[0]) as i64 + if current.len() > 1 { sep_len } else { 0 };
                    current.pop_front();
                }
            }
            current.push_back(d);
            total += len + if current.len() > 1 { sep_len } else { 0 };
        }
        if let Some(doc) = self.join(current.make_contiguous(), sep) {
            docs.push(doc);
        }
        docs
    }
}

/// A separator compiled once: literal text (searched directly), a regex, or "" (chars).
enum Sep {
    Chars,
    Literal(String),
    Re(Regex),
}

impl Sep {
    fn new(pattern: &str) -> Sep {
        if pattern.is_empty() {
            return Sep::Chars;
        }
        match Regex::new(pattern) {
            Some(re) => match re.literal() {
                Some(lit) => Sep::Literal(lit),
                None => Sep::Re(re),
            },
            // not a pattern Python would accept either; treat it as text
            None => Sep::Literal(pattern.to_string()),
        }
    }

    fn found(&self, text: &str) -> bool {
        match self {
            Sep::Chars => true,
            Sep::Literal(l) => text.contains(l.as_str()),
            Sep::Re(re) => re.is_found(text),
        }
    }

    /// `re.split(f"({sep})", text)`.
    fn split_keep(&self, text: &str) -> Vec<String> {
        match self {
            Sep::Chars => unreachable!("handled by the caller"),
            Sep::Literal(l) => {
                let mut out = Vec::new();
                let mut last = 0;
                for (i, _) in text.match_indices(l.as_str()) {
                    out.push(text[last..i].to_string());
                    out.push(l.clone());
                    last = i + l.len();
                }
                out.push(text[last..].to_string());
                out
            }
            Sep::Re(re) => re.split_keep(text),
        }
    }
}

/// langchain `_split_text_with_regex` (empty pieces dropped).
fn split_with(text: &str, sep: &Sep, keep: KeepSeparator) -> Vec<String> {
    let pieces: Vec<String> = if matches!(sep, Sep::Chars) {
        text.chars().map(String::from).collect()
    } else {
        let parts = sep.split_keep(text);
        match keep {
            KeepSeparator::No => parts.into_iter().step_by(2).collect(),
            KeepSeparator::End => {
                let mut v: Vec<String> = (0..parts.len() - 1).step_by(2).map(|i| format!("{}{}", parts[i], parts[i + 1])).collect();
                v.push(parts[parts.len() - 1].clone());
                v
            }
            KeepSeparator::Start => {
                let mut v = vec![parts[0].clone()];
                v.extend((1..parts.len()).step_by(2).map(|i| format!("{}{}", parts[i], parts[i + 1])));
                v
            }
        }
    };
    pieces.into_iter().filter(|s| !s.is_empty()).collect()
}

macro_rules! common_setters {
    () => {
        /// Measure length with `f` (default: chars, as Python `len`).
        pub fn length_function(mut self, f: impl Fn(&str) -> usize + 'a) -> Self {
            self.c.length = Box::new(f);
            self
        }

        /// Where separators go (see [`KeepSeparator`]).
        pub fn keep_separator(mut self, keep: KeepSeparator) -> Self {
            self.c.keep = keep;
            self
        }

        /// Strip whitespace from each chunk (default true).
        pub fn strip_whitespace(mut self, on: bool) -> Self {
            self.c.strip = on;
            self
        }
    };
}

fn common<'a>(chunk_size: usize, chunk_overlap: usize, keep: KeepSeparator) -> Common<'a> {
    assert!(chunk_size > 0, "chunk_size must be > 0"); // langchain: ValueError
    assert!(chunk_overlap <= chunk_size, "chunk_overlap must not be larger than chunk_size"); // langchain: ValueError
    Common { chunk_size, chunk_overlap, length: Box::new(chars_len), keep, strip: true }
}

/// langchain `CharacterTextSplitter`: split on one separator, then merge to `chunk_size`.
///
/// ```
/// let s = stdkit_split::CharacterSplitter::new(10, 0);
/// assert_eq!(s.split("aaa\n\nbbb\n\ncccccc"), ["aaa\n\nbbb", "cccccc"]);
/// ```
pub struct CharacterSplitter<'a> {
    c: Common<'a>,
    separator: String,
    is_regex: bool,
}

impl<'a> CharacterSplitter<'a> {
    /// Separator `"\n\n"` (literal), separators dropped.
    ///
    /// # Panics
    ///
    /// If `chunk_size` is 0 or `chunk_overlap` is larger than `chunk_size` (langchain raises `ValueError`).
    pub fn new(chunk_size: usize, chunk_overlap: usize) -> Self {
        CharacterSplitter { c: common(chunk_size, chunk_overlap, KeepSeparator::No), separator: "\n\n".into(), is_regex: false }
    }

    /// Split on `sep`, a literal string or (`is_regex`) a Python regex.
    ///
    /// ```
    /// let s = stdkit_split::CharacterSplitter::new(3, 0).separator(r"\d", true);
    /// assert_eq!(s.split("a1b2c"), ["a", "b", "c"]);
    /// ```
    pub fn separator(mut self, sep: &str, is_regex: bool) -> Self {
        self.separator = sep.to_string();
        self.is_regex = is_regex;
        self
    }

    common_setters!();

    /// The chunks of `text`.
    pub fn split(&self, text: &str) -> Vec<String> {
        let pattern = if self.is_regex { self.separator.clone() } else { escape(&self.separator) };
        let splits = split_with(text, &Sep::new(&pattern), self.c.keep);
        let lookaround = self.is_regex && ["(?=", "(?<!", "(?<=", "(?!"].iter().any(|p| self.separator.starts_with(p));
        let merge_sep = if self.c.keep != KeepSeparator::No || lookaround { "" } else { self.separator.as_str() };
        self.c.merge(&splits, merge_sep)
    }
}

/// langchain `RecursiveCharacterTextSplitter`: the first separator found splits the text,
/// pieces still too long are split with the next one, and short pieces are merged.
///
/// ```
/// let s = stdkit_split::RecursiveSplitter::new(12, 0);
/// assert_eq!(s.split("one two three four five"), ["one two", "three four", "five"]);
/// ```
pub struct RecursiveSplitter<'a> {
    c: Common<'a>,
    separators: Vec<String>,
    is_regex: bool,
}

impl<'a> RecursiveSplitter<'a> {
    /// Separators `"\n\n"`, `"\n"`, `" "`, `""`, kept at the start of the next piece.
    ///
    /// # Panics
    ///
    /// If `chunk_size` is 0 or `chunk_overlap` is larger than `chunk_size` (langchain raises `ValueError`).
    pub fn new(chunk_size: usize, chunk_overlap: usize) -> Self {
        let separators = ["\n\n", "\n", " ", ""].map(String::from).to_vec();
        RecursiveSplitter { c: common(chunk_size, chunk_overlap, KeepSeparator::Start), separators, is_regex: false }
    }

    /// langchain `from_language`: the language's separators, as regexes.
    ///
    /// ```
    /// use stdkit_split::{Language, RecursiveSplitter};
    /// let s = RecursiveSplitter::for_language(Language::Rust, 12, 0);
    /// assert_eq!(s.split("fn a() {}\nfn b() {}\n"), ["fn a() {}", "fn b() {}"]);
    /// ```
    pub fn for_language(language: Language, chunk_size: usize, chunk_overlap: usize) -> Self {
        let mut s = Self::new(chunk_size, chunk_overlap);
        s.separators = language.separators().iter().map(|x| x.to_string()).collect();
        s.is_regex = true;
        s
    }

    /// Your own separators, literal or (`is_regex`) Python regexes, tried in order.
    pub fn separators(mut self, separators: &[&str], is_regex: bool) -> Self {
        self.separators = separators.iter().map(|s| s.to_string()).collect();
        self.is_regex = is_regex;
        self
    }

    common_setters!();

    /// The chunks of `text`.
    pub fn split(&self, text: &str) -> Vec<String> {
        let compiled: Vec<(String, Sep)> = self
            .separators
            .iter()
            .map(|s| (s.clone(), Sep::new(&if self.is_regex { s.clone() } else { escape(s) })))
            .collect();
        self.split_with(text, &compiled)
    }

    fn split_with(&self, text: &str, separators: &[(String, Sep)]) -> Vec<String> {
        let mut chosen = separators.len().saturating_sub(1);
        let mut rest: &[(String, Sep)] = &[];
        for (i, (s, sep)) in separators.iter().enumerate() {
            if s.is_empty() {
                chosen = i;
                break;
            }
            if sep.found(text) {
                chosen = i;
                rest = &separators[i + 1..];
                break;
            }
        }
        let Some((separator, sep)) = separators.get(chosen) else { return vec![text.to_string()] };
        let splits = split_with(text, sep, self.c.keep);
        let merge_sep = if self.c.keep != KeepSeparator::No { "" } else { separator.as_str() };
        let mut out = Vec::new();
        let mut good: Vec<String> = Vec::new();
        for s in splits {
            if (self.c.length)(&s) < self.c.chunk_size {
                good.push(s);
                continue;
            }
            if !good.is_empty() {
                out.extend(self.c.merge(&good, merge_sep));
                good.clear();
            }
            if rest.is_empty() {
                out.push(s);
            } else {
                out.extend(self.split_with(&s, rest));
            }
        }
        if !good.is_empty() {
            out.extend(self.c.merge(&good, merge_sep));
        }
        out
    }
}

/// langchain `TokenTextSplitter`: windows of `chunk_size` tokens, stepping by
/// `chunk_size - chunk_overlap`, decoded (invalid UTF-8 at window edges becomes U+FFFD).
///
/// ```no_run
/// let enc = stdkit_tokenizer::for_model("gpt-4o").unwrap();
/// let chunks = stdkit_split::token_split(enc, "a long text ...", 512, 64);
/// ```
pub fn token_split(tokenizer: &Tiktoken, text: &str, chunk_size: usize, chunk_overlap: usize) -> Vec<String> {
    assert!(chunk_size > chunk_overlap, "chunk_size must be greater than chunk_overlap");
    let ids = tokenizer.encode_ordinary(text);
    let mut out = Vec::new();
    let mut start = 0;
    while start < ids.len() {
        let end = (start + chunk_size).min(ids.len());
        let bytes = tokenizer.decode_bytes(&ids[start..end]).unwrap_or_default();
        let s = String::from_utf8_lossy(&bytes).into_owned();
        if !s.is_empty() {
            out.push(s);
        }
        if end == ids.len() {
            break;
        }
        start += chunk_size - chunk_overlap;
    }
    out
}
