//! One-call token counting for OpenAI models: finds the vocabulary where Python `tiktoken`
//! caches it, checks its SHA-256 against tiktoken's expected hash, loads it once per process.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::sha256::sha256_hex;
use crate::{Encoding, LoadError, Tiktoken};

/// (encoding, tiktoken cache file name = SHA-1 of the download URL, expected SHA-256).
const FILES: &[(Encoding, &str, &str)] = &[
    (
        Encoding::O200kBase,
        "fb374d419588a4632f3f557e76b4b70aebbca790",
        "446a9538cb6c348e3516120d7c08b09f57c36495e2acfffe59a5bf8b0cfb1a2d",
    ),
    (
        Encoding::Cl100kBase,
        "9b5ad71b2ce5302211f9c61530b329a4922fc6a4",
        "223921b76ee99bde995b7ff738513eef100fb51d18c93597a113bcffe865b2a7",
    ),
];

/// Directories searched, in tiktoken's order: `$TIKTOKEN_CACHE_DIR`, else `$DATA_GYM_CACHE_DIR`,
/// else `<temp dir>/data-gym-cache`.
///
/// ```
/// assert!(!stdkit_tokenizer::cache_dirs().is_empty());
/// ```
pub fn cache_dirs() -> Vec<PathBuf> {
    for var in ["TIKTOKEN_CACHE_DIR", "DATA_GYM_CACHE_DIR"] {
        if let Some(v) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            return vec![PathBuf::from(v)];
        }
    }
    vec![std::env::temp_dir().join("data-gym-cache")]
}

impl Tiktoken {
    /// Loads `encoding` from `dir`, where the file is named as in tiktoken's cache or
    /// `<encoding>.tiktoken`, and checks its SHA-256 against tiktoken's expected hash.
    ///
    /// ```
    /// use stdkit_tokenizer::{Encoding, LoadError, Tiktoken};
    /// let err = Tiktoken::load_from_dir(Encoding::O200kBase, "/no/such/dir").unwrap_err();
    /// assert!(matches!(err, LoadError::NotFound { .. }));
    /// ```
    pub fn load_from_dir(encoding: Encoding, dir: impl AsRef<Path>) -> Result<Tiktoken, LoadError> {
        let (_, cache_name, want) = FILES.iter().find(|f| f.0 == encoding).expect("every encoding is listed");
        let dir = dir.as_ref();
        let candidates = [dir.join(cache_name), dir.join(format!("{}.tiktoken", encoding.name()))];
        let Some(path) = candidates.iter().find(|p| p.is_file()) else {
            return Err(LoadError::NotFound { encoding: encoding.name(), searched: candidates.to_vec() });
        };
        let data = std::fs::read(path).map_err(LoadError::Io)?;
        if sha256_hex(&data) != *want {
            return Err(LoadError::HashMismatch { path: path.clone() });
        }
        Tiktoken::from_tiktoken_bytes(encoding, &data)
    }
}

static LOADED: Mutex<Vec<(Encoding, &'static Tiktoken)>> = Mutex::new(Vec::new());

/// The encoding for an OpenAI model or encoding name, loaded from [`cache_dirs`] on first use.
///
/// ```no_run
/// let enc = stdkit_tokenizer::for_model("gpt-4o")?;
/// assert_eq!(enc.encode_ordinary("Hello, world!").len(), 4);
/// # Ok::<(), stdkit_tokenizer::LoadError>(())
/// ```
pub fn for_model(model: &str) -> Result<&'static Tiktoken, LoadError> {
    let encoding = Encoding::for_model(model)
        .or_else(|| Encoding::from_name(model))
        .ok_or_else(|| LoadError::UnknownModel(model.to_string()))?;
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, t)) = loaded.iter().find(|(e, _)| *e == encoding) {
        return Ok(t);
    }
    let mut last = None;
    for dir in cache_dirs() {
        match Tiktoken::load_from_dir(encoding, &dir) {
            Ok(t) => {
                let t: &'static Tiktoken = Box::leak(Box::new(t));
                loaded.push((encoding, t));
                return Ok(t);
            }
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("at least one cache dir"))
}

/// Number of tokens in `text` for an OpenAI model (special-token text counts as ordinary text).
///
/// ```no_run
/// assert_eq!(stdkit_tokenizer::count("gpt-4o", "Hello, world!")?, 4);
/// # Ok::<(), stdkit_tokenizer::LoadError>(())
/// ```
pub fn count(model: &str, text: &str) -> Result<usize, LoadError> {
    Ok(for_model(model)?.count(text))
}
