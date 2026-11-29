//! tiktoken-format byte-pair encoding.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

pub use crate::encoding::Encoding;

/// Why an encoding file could not be loaded.
///
/// ```
/// use stdkit_tokenizer::{Encoding, LoadError, Tiktoken};
/// let err = Tiktoken::from_tiktoken_bytes(Encoding::Cl100kBase, b"!!! 0\n").unwrap_err();
/// assert!(matches!(err, LoadError::Format { line: 1, .. }));
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub enum LoadError {
    /// The file could not be read.
    Io(std::io::Error),
    /// A line is not `<base64> <rank>`.
    Format {
        /// 1-based line number.
        line: usize,
        /// What is wrong.
        msg: &'static str,
    },
    /// The name is neither a known OpenAI model nor an encoding name.
    UnknownModel(String),
    /// No vocabulary file in the searched places.
    NotFound {
        /// Encoding name, e.g. `o200k_base`.
        encoding: &'static str,
        /// Paths tried.
        searched: Vec<std::path::PathBuf>,
    },
    /// The file's SHA-256 differs from tiktoken's expected hash.
    HashMismatch {
        /// The file read.
        path: std::path::PathBuf,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "cannot read encoding file: {e}"),
            LoadError::Format { line, msg } => write!(f, "line {line}: {msg}"),
            LoadError::UnknownModel(m) => write!(f, "unknown OpenAI model or encoding: {m}"),
            LoadError::NotFound { encoding, searched } => write!(
                f,
                "{encoding} vocabulary not found (tried {searched:?}); run Python tiktoken once, or download \
                 https://openaipublic.blob.core.windows.net/encodings/{encoding}.tiktoken into $TIKTOKEN_CACHE_DIR"
            ),
            LoadError::HashMismatch { path } => write!(f, "{}: SHA-256 differs from tiktoken's expected hash", path.display()),
        }
    }
}

impl std::error::Error for LoadError {}

/// A loaded tiktoken encoding: encode, decode and count tokens.
///
/// The vocabulary file is not bundled; load the `.tiktoken` file published by
/// OpenAI (e.g. `o200k_base.tiktoken`). For tests, [`from_ranks`](Self::from_ranks)
/// builds an encoding from an explicit list.
///
/// ```
/// use stdkit_tokenizer::{Encoding, Tiktoken};
/// // a toy vocabulary: every single byte, plus "he", "ll", "hell", "hello"
/// let mut ranks: Vec<(Vec<u8>, u32)> = (0..=255u8).map(|b| (vec![b], b as u32)).collect();
/// for (i, w) in ["he", "ll", "hell", "hello"].iter().enumerate() {
///     ranks.push((w.as_bytes().to_vec(), 256 + i as u32));
/// }
/// let enc = Tiktoken::from_ranks(Encoding::Cl100kBase, ranks);
/// assert_eq!(enc.encode_ordinary("hello"), [259]);
/// assert_eq!(enc.count("hello hell"), 3); // "hello", " ", "hell"... " hell" is one piece
/// assert_eq!(enc.decode(&enc.encode_ordinary("hello hell")).unwrap(), "hello hell");
/// ```
#[derive(Debug, Clone)]
pub struct Tiktoken {
    encoding: Encoding,
    ranks: HashMap<Vec<u8>, u32>,
    decoder: HashMap<u32, Vec<u8>>,
}

impl Tiktoken {
    /// Loads a `.tiktoken` file (`<base64 token bytes> <rank>` per line).
    ///
    /// ```no_run
    /// use stdkit_tokenizer::{Encoding, Tiktoken};
    /// let enc = Tiktoken::load(Encoding::O200kBase, "o200k_base.tiktoken")?;
    /// println!("{} tokens", enc.count("Hello, world!"));
    /// # Ok::<(), stdkit_tokenizer::LoadError>(())
    /// ```
    pub fn load(encoding: Encoding, path: impl AsRef<Path>) -> Result<Tiktoken, LoadError> {
        let data = std::fs::read(path).map_err(LoadError::Io)?;
        Tiktoken::from_tiktoken_bytes(encoding, &data)
    }

    /// Parses the contents of a `.tiktoken` file.
    ///
    /// ```
    /// use stdkit_tokenizer::{Encoding, Tiktoken};
    /// let enc = Tiktoken::from_tiktoken_bytes(Encoding::Cl100kBase, b"YQ== 0\nYg== 1\nYWI= 2\n").unwrap();
    /// assert_eq!(enc.encode_ordinary("ab"), [2]);
    /// ```
    pub fn from_tiktoken_bytes(encoding: Encoding, data: &[u8]) -> Result<Tiktoken, LoadError> {
        let mut ranks = Vec::new();
        for (n, line) in data.split(|&b| b == b'\n').enumerate() {
            if line.is_empty() {
                continue;
            }
            let bad = |msg| LoadError::Format { line: n + 1, msg };
            let sp = line.iter().position(|&b| b == b' ').ok_or_else(|| bad("missing space"))?;
            let token = base64_decode(&line[..sp]).ok_or_else(|| bad("invalid base64"))?;
            let rank = std::str::from_utf8(&line[sp + 1..])
                .ok()
                .and_then(|r| r.trim_end_matches('\r').parse::<u32>().ok())
                .ok_or_else(|| bad("invalid rank"))?;
            ranks.push((token, rank));
        }
        Ok(Tiktoken::from_ranks(encoding, ranks))
    }

    /// Builds an encoding from `(token bytes, rank)` pairs.
    ///
    /// ```
    /// use stdkit_tokenizer::{Encoding, Tiktoken};
    /// let enc = Tiktoken::from_ranks(Encoding::Cl100kBase, vec![(b"a".to_vec(), 0)]);
    /// assert_eq!(enc.encode_ordinary("a"), [0]);
    /// ```
    pub fn from_ranks(encoding: Encoding, ranks: Vec<(Vec<u8>, u32)>) -> Tiktoken {
        let decoder = ranks.iter().map(|(b, r)| (*r, b.clone())).collect();
        Tiktoken { encoding, ranks: ranks.into_iter().collect(), decoder }
    }

    /// The encoding this vocabulary is used with.
    ///
    /// ```
    /// use stdkit_tokenizer::{Encoding, Tiktoken};
    /// assert_eq!(Tiktoken::from_ranks(Encoding::O200kBase, vec![]).encoding(), Encoding::O200kBase);
    /// ```
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// Number of ordinary (non-special) tokens in the vocabulary.
    ///
    /// ```
    /// use stdkit_tokenizer::{Encoding, Tiktoken};
    /// assert_eq!(Tiktoken::from_ranks(Encoding::O200kBase, vec![(b"x".to_vec(), 0)]).vocab_size(), 1);
    /// ```
    pub fn vocab_size(&self) -> usize {
        self.ranks.len()
    }

    /// Token ids, treating special-token text as ordinary text (tiktoken `encode_ordinary`).
    ///
    /// ```
    /// # use stdkit_tokenizer::{Encoding, Tiktoken};
    /// # let enc = Tiktoken::from_ranks(Encoding::Cl100kBase, (0..=255u8).map(|b| (vec![b], b as u32)).collect());
    /// assert_eq!(enc.encode_ordinary("ab"), [97, 98]);
    /// ```
    pub fn encode_ordinary(&self, text: &str) -> Vec<u32> {
        let mut out = Vec::new();
        for piece in self.encoding.split(text) {
            self.encode_piece(piece.as_bytes(), &mut out);
        }
        out
    }

    /// Token ids with every special token recognised
    /// (tiktoken `encode(text, allowed_special="all")`).
    ///
    /// ```
    /// # use stdkit_tokenizer::{Encoding, Tiktoken};
    /// # let enc = Tiktoken::from_ranks(Encoding::Cl100kBase, (0..=255u8).map(|b| (vec![b], b as u32)).collect());
    /// assert_eq!(enc.encode_with_special("a<|endoftext|>"), [97, 100257]);
    /// ```
    pub fn encode_with_special(&self, text: &str) -> Vec<u32> {
        let specials = self.encoding.special_tokens();
        let mut out = Vec::new();
        let mut rest = text;
        loop {
            let next = specials
                .iter()
                .filter_map(|&(s, id)| rest.find(s).map(|at| (at, s, id)))
                .min_by_key(|&(at, _, _)| at);
            match next {
                Some((at, s, id)) => {
                    out.extend(self.encode_ordinary(&rest[..at]));
                    out.push(id);
                    rest = &rest[at + s.len()..];
                }
                None => {
                    out.extend(self.encode_ordinary(rest));
                    return out;
                }
            }
        }
    }

    /// Number of tokens in `text` (ordinary encoding).
    ///
    /// ```
    /// # use stdkit_tokenizer::{Encoding, Tiktoken};
    /// # let enc = Tiktoken::from_ranks(Encoding::Cl100kBase, (0..=255u8).map(|b| (vec![b], b as u32)).collect());
    /// assert_eq!(enc.count("abc"), 3);
    /// ```
    pub fn count(&self, text: &str) -> usize {
        self.encode_ordinary(text).len()
    }

    /// Bytes for `ids` (special tokens included); `None` for an unknown id.
    ///
    /// ```
    /// # use stdkit_tokenizer::{Encoding, Tiktoken};
    /// # let enc = Tiktoken::from_ranks(Encoding::Cl100kBase, (0..=255u8).map(|b| (vec![b], b as u32)).collect());
    /// assert_eq!(enc.decode_bytes(&[104, 105]).unwrap(), b"hi");
    /// assert!(enc.decode_bytes(&[999_999]).is_none());
    /// ```
    pub fn decode_bytes(&self, ids: &[u32]) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        for id in ids {
            match self.decoder.get(id) {
                Some(b) => out.extend_from_slice(b),
                None => out.extend_from_slice(self.encoding.special_tokens().iter().find(|(_, i)| i == id)?.0.as_bytes()),
            }
        }
        Some(out)
    }

    /// Text for `ids`, with invalid UTF-8 replaced by U+FFFD (tiktoken `decode`).
    ///
    /// ```
    /// # use stdkit_tokenizer::{Encoding, Tiktoken};
    /// # let enc = Tiktoken::from_ranks(Encoding::Cl100kBase, (0..=255u8).map(|b| (vec![b], b as u32)).collect());
    /// assert_eq!(enc.decode(&[104, 105, 100257]).unwrap(), "hi<|endoftext|>");
    /// ```
    pub fn decode(&self, ids: &[u32]) -> Option<String> {
        self.decode_bytes(ids).map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// Byte-pair merge of one piece, as tiktoken's `_byte_pair_merge`.
    fn encode_piece(&self, piece: &[u8], out: &mut Vec<u32>) {
        if let Some(&r) = self.ranks.get(piece) {
            out.push(r);
            return;
        }
        // parts[i] = (start offset, rank of the pair starting here)
        let rank_of = |parts: &[(usize, u32)], i: usize| -> u32 {
            match (parts.get(i), parts.get(i + 2)) {
                (Some(&(s, _)), Some(&(e, _))) => self.ranks.get(&piece[s..e]).copied().unwrap_or(u32::MAX),
                _ => u32::MAX,
            }
        };
        let mut parts: Vec<(usize, u32)> = (0..=piece.len()).map(|i| (i, u32::MAX)).collect();
        for i in 0..parts.len().saturating_sub(2) {
            parts[i].1 = rank_of(&parts, i);
        }
        loop {
            let (min_i, min_rank) = parts[..parts.len() - 1]
                .iter()
                .enumerate()
                .map(|(i, &(_, r))| (i, r))
                .min_by_key(|&(i, r)| (r, i))
                .unwrap_or((0, u32::MAX));
            if min_rank == u32::MAX {
                break;
            }
            parts.remove(min_i + 1);
            parts[min_i].1 = rank_of(&parts, min_i);
            if min_i > 0 {
                parts[min_i - 1].1 = rank_of(&parts, min_i - 1);
            }
        }
        for w in parts.windows(2) {
            let bytes = &piece[w[0].0..w[1].0];
            // every single byte is in a byte-level vocabulary; u32::MAX marks a gap otherwise
            out.push(self.ranks.get(bytes).copied().unwrap_or(u32::MAX));
        }
    }
}

/// Standard base64 (with padding), as used in `.tiktoken` files.
fn base64_decode(s: &[u8]) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    }
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    for chunk in s.chunks(4) {
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 {
            return None;
        }
        let mut n = 0u32;
        for &c in &chunk[..4 - pad] {
            n = n << 6 | val(c)?;
        }
        n <<= 6 * pad as u32;
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::base64_decode;

    #[test]
    fn base64() {
        assert_eq!(base64_decode(b"aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode(b"aGk=").unwrap(), b"hi");
        assert_eq!(base64_decode(b"YWJj").unwrap(), b"abc");
        assert!(base64_decode(b"a===").is_none());
        assert!(base64_decode(b"abc").is_none());
    }
}
