//! `load_from_dir` with both file layouts under `<workspace>/.refs`, hash checking, and
//! name resolution for the one-call API.

use std::path::{Path, PathBuf};

use stdkit_tokenizer::{Encoding, LoadError, Tiktoken};

fn refs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs")
}

#[test]
fn loads_named_and_tiktoken_cache_layouts() {
    for dir in [refs().join("tokenizers/openai"), refs().join("tiktoken-cache")] {
        for enc in [Encoding::O200kBase, Encoding::Cl100kBase] {
            let t = Tiktoken::load_from_dir(enc, &dir).unwrap_or_else(|e| panic!("{dir:?} {enc:?}: {e}"));
            assert_eq!(t.encode_ordinary("Hello, world!").len(), 4, "{enc:?}");
        }
    }
}

#[test]
fn rejects_a_changed_file() {
    let dir = std::env::temp_dir().join(format!("stdkit-tokenizer-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cl100k_base.tiktoken"), "YQ== 0\n").unwrap();
    let err = Tiktoken::load_from_dir(Encoding::Cl100kBase, &dir).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(matches!(err, LoadError::HashMismatch { .. }), "{err}");
}

#[test]
fn unknown_model_is_an_error() {
    let err = stdkit_tokenizer::count("claude-opus-5-5", "x").unwrap_err();
    assert!(matches!(err, LoadError::UnknownModel(_)), "{err}");
}
