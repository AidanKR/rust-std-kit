//! Corpus, splitter settings, and the Python harness shared by the comparison test and the
//! benchmark.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use stdkit_split::{token_split, CharacterSplitter, KeepSeparator, Language, RecursiveSplitter};
use stdkit_tokenizer::{Encoding, Tiktoken};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

pub fn skip() -> bool {
    std::env::var_os("STDKIT_SKIP_SPLIT_TOOLS").is_some()
}

pub fn cl100k() -> Tiktoken {
    Tiktoken::load_from_dir(Encoding::Cl100kBase, root().join(".refs/tiktoken-cache")).unwrap()
}

fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) && p.metadata().is_ok_and(|m| m.len() > 3000) {
            out.push(p);
        }
    }
}

fn read_all(mut v: Vec<PathBuf>, limit: usize) -> Vec<String> {
    v.sort();
    v.into_iter().filter_map(|p| std::fs::read_to_string(p).ok()).take(limit).collect()
}

/// Plain text (tags removed, line breaks kept) of Readability's 130 `expected.html` pages.
pub fn page_texts() -> Vec<String> {
    let dir = root().join(".refs/readability/test/test-pages");
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    pages.sort();
    pages
        .iter()
        .map(|p| {
            let html = std::fs::read_to_string(p.join("expected.html")).unwrap();
            let (mut text, mut tag) = (String::new(), false);
            for c in html.chars() {
                match c {
                    '<' => tag = true,
                    '>' => tag = false,
                    _ if !tag => text.push(c),
                    _ => {}
                }
            }
            text
        })
        .collect()
}

/// (name, texts): web text, Markdown, HTML, Rust, Python, JavaScript.
pub fn corpus() -> Vec<(&'static str, Vec<String>)> {
    let pages = root().join(".refs/readability/test/test-pages");
    let mut html = Vec::new();
    files(&pages, "html", &mut html);
    let html: Vec<PathBuf> = html.into_iter().filter(|p| p.ends_with("source.html")).collect();
    let html = read_all(html, 40);
    let markdown: Vec<String> = html.iter().map(|h| stdkit_html::to_markdown(h)).collect();
    let (mut rs, mut py, mut js) = (Vec::new(), Vec::new(), Vec::new());
    files(&root().join("crates"), "rs", &mut rs);
    files(&root().join(".refs/json-repair-venv/lib/python3.12/site-packages/langchain_text_splitters"), "py", &mut py);
    files(&root().join(".refs/json-repair-venv/lib/python3.12/site-packages/jmespath"), "py", &mut py);
    files(&root().join(".refs/json-repair-venv/lib/python3.12/site-packages/semchunk"), "py", &mut py);
    files(&root().join(".refs/npm-fuzzy/node_modules/fuse.js/dist"), "cjs", &mut js);
    files(&root().join(".refs/npm-diff/node_modules/diff/libcjs"), "js", &mut js);
    files(&root().join(".refs/npm-jsonpath/node_modules/jsonpath-plus/dist"), "cjs", &mut js);
    vec![
        ("web text", page_texts()),
        ("markdown", markdown),
        ("html", html),
        ("rust", read_all(rs, 60)),
        ("python", read_all(py, 40)),
        ("javascript", read_all(js, 20)),
    ]
}

/// A splitter setting, as a langchain / semchunk call in Python and the same in Rust.
#[derive(Clone, Copy)]
pub struct Setting {
    pub name: &'static str,
    /// Python expression building the splitter `S` (langchain) or a semchunk call.
    pub python: &'static str,
    pub corpus: &'static [&'static str],
}

pub const SETTINGS: &[Setting] = &[
    Setting { name: "recursive 200/0", python: "ch.RecursiveCharacterTextSplitter(chunk_size=200, chunk_overlap=0)", corpus: &["web text", "markdown"] },
    Setting { name: "recursive 1000/200", python: "ch.RecursiveCharacterTextSplitter(chunk_size=1000, chunk_overlap=200)", corpus: &["web text", "markdown", "rust"] },
    Setting { name: "recursive 300/50 keep end", python: "ch.RecursiveCharacterTextSplitter(chunk_size=300, chunk_overlap=50, keep_separator='end')", corpus: &["web text"] },
    Setting { name: "recursive 300/0 no keep", python: "ch.RecursiveCharacterTextSplitter(chunk_size=300, chunk_overlap=0, keep_separator=False)", corpus: &["web text"] },
    Setting { name: "character 500/50", python: "ch.CharacterTextSplitter(chunk_size=500, chunk_overlap=50)", corpus: &["web text", "markdown"] },
    Setting { name: "character regex \\n+ 400/0", python: "ch.CharacterTextSplitter(chunk_size=400, chunk_overlap=0, separator=r'\\n+', is_separator_regex=True)", corpus: &["web text"] },
    Setting { name: "markdown 400/40", python: "ch.RecursiveCharacterTextSplitter.from_language(base.Language.MARKDOWN, chunk_size=400, chunk_overlap=40)", corpus: &["markdown"] },
    Setting { name: "html 400/40", python: "ch.RecursiveCharacterTextSplitter.from_language(base.Language.HTML, chunk_size=400, chunk_overlap=40)", corpus: &["html"] },
    Setting { name: "rust 400/40", python: "ch.RecursiveCharacterTextSplitter.from_language(base.Language.RUST, chunk_size=400, chunk_overlap=40)", corpus: &["rust"] },
    Setting { name: "python 400/40", python: "ch.RecursiveCharacterTextSplitter.from_language(base.Language.PYTHON, chunk_size=400, chunk_overlap=40)", corpus: &["python"] },
    Setting { name: "js 400/40", python: "ch.RecursiveCharacterTextSplitter.from_language(base.Language.JS, chunk_size=400, chunk_overlap=40)", corpus: &["javascript"] },
    Setting { name: "recursive cl100k 256/32", python: "ch.RecursiveCharacterTextSplitter.from_tiktoken_encoder(encoding_name='cl100k_base', chunk_size=256, chunk_overlap=32)", corpus: &["web text", "rust"] },
    Setting { name: "token cl100k 128/16", python: "base.TokenTextSplitter(encoding_name='cl100k_base', chunk_size=128, chunk_overlap=16)", corpus: &["web text", "rust"] },
    Setting { name: "semchunk cl100k 128", python: "SEM(128, TOK, 0)", corpus: &["web text", "markdown", "rust", "python"] },
    Setting { name: "semchunk cl100k 512", python: "SEM(512, TOK, 0)", corpus: &["web text", "markdown"] },
    Setting { name: "semchunk cl100k 256 overlap 0.25", python: "SEM(256, TOK, 0.25)", corpus: &["web text", "rust"] },
    Setting { name: "semchunk chars 300", python: "SEM(300, len, 0)", corpus: &["web text", "html"] },
];

/// Our chunks for setting `name`.
pub fn ours(name: &str, text: &str, enc: &Tiktoken) -> Vec<String> {
    let tok = |s: &str| enc.count(s);
    let lang = |l, size, ov| RecursiveSplitter::for_language(l, size, ov).split(text);
    match name {
        "recursive 200/0" => RecursiveSplitter::new(200, 0).split(text),
        "recursive 1000/200" => RecursiveSplitter::new(1000, 200).split(text),
        "recursive 300/50 keep end" => RecursiveSplitter::new(300, 50).keep_separator(KeepSeparator::End).split(text),
        "recursive 300/0 no keep" => RecursiveSplitter::new(300, 0).keep_separator(KeepSeparator::No).split(text),
        "character 500/50" => CharacterSplitter::new(500, 50).split(text),
        "character regex \\n+ 400/0" => CharacterSplitter::new(400, 0).separator(r"\n+", true).split(text),
        "markdown 400/40" => lang(Language::Markdown, 400, 40),
        "html 400/40" => lang(Language::Html, 400, 40),
        "rust 400/40" => lang(Language::Rust, 400, 40),
        "python 400/40" => lang(Language::Python, 400, 40),
        "js 400/40" => lang(Language::Js, 400, 40),
        "recursive cl100k 256/32" => RecursiveSplitter::new(256, 32).length_function(tok).split(text),
        "token cl100k 128/16" => token_split(enc, text, 128, 16),
        "semchunk cl100k 128" => stdkit_split::semchunk(text, 128, &tok),
        "semchunk cl100k 512" => stdkit_split::semchunk(text, 512, &tok),
        "semchunk cl100k 256 overlap 0.25" => stdkit_split::semchunk_offsets(text, 256, &tok, 0.25).0,
        "semchunk chars 300" => stdkit_split::semchunk(text, 300, &|s: &str| s.chars().count()),
        _ => unreachable!("{name}"),
    }
}

/// Reads `setting\ttext` lines (hex) and prints the chunks as hex JSON, one line per case.
pub const PY: &str = r#"
import sys, json, os, logging
logging.disable(logging.WARNING)  # langchain warns on chunks over the size
sys.path.insert(0, sys.argv[1])
import lc_stub, semchunk, tiktoken
base, ch = lc_stub.load(sys.argv[2])
enc = tiktoken.get_encoding("cl100k_base")
TOK = lambda s: len(enc.encode(s))
SEM = lambda size, counter, ov: (lambda t: semchunk.chunk(t, size, counter, memoize=False, overlap=ov or None))
made = {}
for l in sys.stdin.read().split("\n"):
    if not l: continue
    expr, text = (bytes.fromhex(p).decode() for p in l.split("\t"))
    if expr not in made:
        made[expr] = eval(expr)
    f = made[expr]
    chunks = f(text) if callable(f) and not hasattr(f, "split_text") else f.split_text(text)
    print(json.dumps(chunks).encode().hex())
"#;

pub fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(s: &str) -> String {
    String::from_utf8((0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()).unwrap()
}

pub fn python_chunks(cases: &[(String, String)]) -> Vec<String> {
    let py = root().join(".refs/json-repair-venv/bin/python");
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let site = root().join(".refs/json-repair-venv/lib/python3.12/site-packages");
    let mut child = Command::new(&py)
        .args(["-I", "-B", "-c", PY, tests.to_str().unwrap(), site.to_str().unwrap()])
        .env("TIKTOKEN_CACHE_DIR", root().join(".refs/tiktoken-cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut w = child.stdin.take().unwrap();
    let text: String = cases.iter().map(|(e, t)| format!("{}\t{}\n", hex(e), hex(t))).collect();
    let th = std::thread::spawn(move || w.write_all(text.as_bytes()).unwrap());
    let out = child.wait_with_output().unwrap();
    th.join().unwrap();
    assert!(out.status.success(), "python failed");
    let rows: Vec<String> = String::from_utf8(out.stdout).unwrap().lines().map(str::to_string).collect();
    assert_eq!(rows.len(), cases.len());
    rows
}
