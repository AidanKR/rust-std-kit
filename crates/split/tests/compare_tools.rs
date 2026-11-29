//! Compares with langchain-text-splitters 1.1.3 (base.py and character.py, loaded without
//! langchain-core, see `lc_stub.py`) and semchunk 4.1.1, run live in Python, with tiktoken
//! 0.14.0's cl100k_base where lengths are tokens. Corpus: Readability's test pages (text,
//! HTML, Markdown made by stdkit-html), this repository's Rust files, Python and JavaScript
//! files from `.refs`. Every chunk list must be equal.
//!
//! Set `STDKIT_SKIP_SPLIT_TOOLS=1` to skip; otherwise missing tools fail the test.

mod common;

use common::*;

#[test]
fn chunks_equal_langchain_and_semchunk() {
    if skip() {
        return;
    }
    let enc = cl100k();
    let corpus = corpus();
    let mut cases: Vec<(&Setting, String)> = Vec::new();
    for st in SETTINGS {
        for (name, texts) in &corpus {
            if st.corpus.contains(name) {
                cases.extend(texts.iter().map(|t| (st, t.clone())));
            }
        }
    }
    let theirs = python_chunks(&cases.iter().map(|(st, t)| (st.python.to_string(), t.clone())).collect::<Vec<_>>());
    let mut rows: Vec<(&str, usize, usize, usize)> = SETTINGS.iter().map(|s| (s.name, 0, 0, 0)).collect();
    let mut bad = Vec::new();
    for ((st, text), t) in cases.iter().zip(&theirs) {
        let want: Vec<String> = stdkit_json::from_str(&unhex(t)).unwrap().as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        let got = ours(st.name, text, &enc);
        let row = rows.iter_mut().find(|r| r.0 == st.name).unwrap();
        row.1 += 1;
        row.3 += want.len();
        if got == want {
            row.2 += 1;
        } else {
            let k = got.iter().zip(&want).position(|(a, b)| a != b).unwrap_or(got.len().min(want.len()));
            bad.push(format!("{}: {} vs {} chunks, first difference at {k}: ours {:?}, theirs {:?}", st.name, got.len(), want.len(), got.get(k).map(|s| s.chars().take(80).collect::<String>()), want.get(k).map(|s| s.chars().take(80).collect::<String>())));
        }
    }
    eprintln!("{:<34} {:>6} {:>6} {:>8}", "setting", "texts", "equal", "chunks");
    for (n, a, b, c) in &rows {
        eprintln!("{n:<34} {a:>6} {b:>6} {c:>8}");
    }
    let sum = |f: fn(&(&str, usize, usize, usize)) -> usize| rows.iter().map(f).sum::<usize>();
    eprintln!("{:<34} {:>6} {:>6} {:>8}", "all", sum(|r| r.1), sum(|r| r.2), sum(|r| r.3));
    for b in bad.iter().take(20) {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty(), "{} texts differ", bad.len());
}

#[test]
fn every_language_preset_equals_langchain() {
    if skip() {
        return;
    }
    use stdkit_split::{Language, RecursiveSplitter};
    let corpus = corpus();
    let sample: Vec<String> = corpus.iter().flat_map(|(_, t)| t.iter().take(4).cloned()).collect();
    let mut cases = Vec::new();
    let mut ours = Vec::new();
    for l in Language::ALL {
        for t in &sample {
            cases.push((format!("ch.RecursiveCharacterTextSplitter.from_language(base.Language('{}'), chunk_size=300, chunk_overlap=30)", l.name()), t.clone()));
            ours.push((l, RecursiveSplitter::for_language(l, 300, 30).split(t)));
        }
    }
    let theirs = python_chunks(&cases);
    let mut bad = Vec::new();
    for ((l, got), t) in ours.iter().zip(&theirs) {
        let want: Vec<String> = stdkit_json::from_str(&unhex(t)).unwrap().as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        if *got != want {
            bad.push(l.name());
        }
    }
    eprintln!("languages {}, texts each {}, cases {}, equal {}", Language::ALL.len(), sample.len(), ours.len(), ours.len() - bad.len());
    assert!(bad.is_empty(), "differ: {bad:?}");
}
