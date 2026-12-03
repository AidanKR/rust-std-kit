//! Token ids against tiktoken 0.14.0 on the same inputs, using the real
//! `o200k_base.tiktoken` / `cl100k_base.tiktoken` files from `<workspace>/.refs/tokenizers/openai`.
//!
//! Missing files or tools fail the test unless `STDKIT_SKIP_TIKTOKEN=1` is set.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use stdkit_tokenizer::{Encoding, Tiktoken};

fn refs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs")
}

const PY: &str = r#"
import sys, os, tiktoken.load as L
from tiktoken.core import Encoding
from tiktoken_ext import openai_public as op
name, path = sys.argv[1], sys.argv[2]
spec = getattr(op, name)()
enc = Encoding(name=name, pat_str=spec["pat_str"], mergeable_ranks=L.load_tiktoken_bpe(path), special_tokens=spec["special_tokens"])
out = []
for line in sys.stdin.read().split("\n"):
    if not line: continue
    t = bytes.fromhex(line[1:]).decode("utf-8")
    a = enc.encode_ordinary(t)
    b = enc.encode(t, allowed_special="all")
    out.append(",".join(map(str, a)) + "|" + ",".join(map(str, b)))
sys.stdout.write("\n".join(out))
"#;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn corpus() -> Vec<String> {
    let mut c: Vec<String> = [
        "", " ", "  ", "\n", "\n\n", " \n ", "\r\n", "\t\t x", "Hello, world!", "Hello world's  end\n\n x",
        "I'm here, you're there, they've gone, we'll see, he'd know, it's ok", "I'M HERE YOU'RE", "'s 't 'S 'T 'ſ",
        "12345 1234567 3.14159 -42 1e10 0x1F", "camelCaseIdentifier HTTPServer getHTTPResponse iPhone",
        "fn main() {\n    println!(\"hi\");\n}\n", "    indented\n\ttabbed\n", "a  b   c    d", "x\n\n\ny",
        "안녕하세요, 세계! 한국어 토큰 계산", "日本語のテキストです。", "中文文本，标点。", "Ünïcödé çàfé naïve",
        "Привет, мир! Это тест.", "مرحبا بالعالم", "שלום עולם", "नमस्ते दुनिया", "ไทย ภาษา", "Ελληνικά κείμενο",
        "e\u{301}cole caf\u{e9}", "😀😃😄 👍🏽 👨‍👩‍👧", "<|endoftext|>", "a<|endoftext|>b<|endofprompt|>",
        "<|fim_prefix|>x<|fim_suffix|>y<|fim_middle|>", "path/to/file.txt //comment\n/", "a\u{a0}b\u{2003}c\u{3000}d",
        "\u{2028}\u{2029}\u{85}", "https://example.com/a?b=c&d=e#f", "$$$ ### @@@ !!! ???", "...,,,;;;:::",
        "ALLCAPSWORDWITHNOSPACESATALL", "١٢٣٤٥ ௧௨௩", "Ⅻ ⅻ ½ ²³", "ǅungla ǈ", "ᾈᾉ ᾼ", "\u{0}\u{1}\u{7f}",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    c.push("abc ".repeat(500));
    c.push("A".repeat(3000));
    c.push(format!("{}{}", "\n".repeat(50), " ".repeat(50)));
    let mut rng = Rng(0x5DEE_CE66_D1CE_4E5B);
    const POOL: &[char] = &[
        'a', 'Z', 'é', 'Ǆ', 'ǅ', '한', '日', '\u{301}', '\u{903}', '٣', '½', ' ', '\n', '\r', '\t', '\u{a0}', '\'',
        's', 'S', 'ſ', 'l', 'L', 'd', 'v', 'e', 'm', 't', 'r', '/', '.', ',', '-', '😀', '\u{200d}', '0', '9', '_', '"',
    ];
    for _ in 0..1500 {
        let n = rng.below(40);
        c.push((0..n).map(|_| POOL[rng.below(POOL.len())]).collect());
    }
    // random code points from every plane, to find Unicode table differences
    for _ in 0..1500 {
        let n = 1 + rng.below(12);
        let s: String = (0..n)
            .filter_map(|_| {
                let cp = match rng.below(4) {
                    0 => rng.below(0x3000) as u32,
                    1 => rng.below(0x10000) as u32,
                    2 => 0x10000 + rng.below(0x20000) as u32,
                    _ => rng.below(0x110000) as u32,
                };
                char::from_u32(cp)
            })
            .collect();
        c.push(s);
    }
    c
}

/// Long runs with no split point (a quadratic merge or split takes seconds on these)
/// and a 1 MB random mixed text.
fn long_inputs() -> Vec<String> {
    let mut c: Vec<String> = ["a", " ", "7", "A", "\n", "é", "한"].iter().map(|u| u.repeat(100_000)).collect();
    c.push(format!("{}{}", "ab".repeat(50_000), "1".repeat(50_000)));
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    const POOL: &[&str] = &[
        "a", "b", "e", "t", "s", "Z", "Q", " ", " ", " ", "\n", "\t", "0", "5", "9", ".", ",", "'", "'s", "-", "/", "é", "한", "日",
        "\u{301}", "😀", "the", " of", "ing", "  ", "\r\n",
    ];
    let mut s = String::new();
    while s.len() < 1_000_000 {
        // runs of one item now and then, so long pieces appear inside the mixed text too
        let item = POOL[rng.below(POOL.len())];
        let n = if rng.below(50) == 0 { 1 + rng.below(3000) } else { 1 };
        s.push_str(&item.repeat(n));
    }
    c.push(s);
    c
}

fn parse(ids: &str) -> Vec<u32> {
    if ids.is_empty() { Vec::new() } else { ids.split(',').map(|x| x.parse().unwrap()).collect() }
}

fn compare(encoding: Encoding, inputs: Vec<String>, label: &str) {
    if std::env::var_os("STDKIT_SKIP_TIKTOKEN").is_some() {
        return;
    }
    let file = refs().join(format!("tokenizers/openai/{}.tiktoken", encoding.name()));
    let python = refs().join("json-repair-venv/bin/python");
    assert!(file.exists() && python.exists(), "missing {file:?} or {python:?} (set STDKIT_SKIP_TIKTOKEN=1 to skip)");
    let enc = Tiktoken::load(encoding, &file).unwrap();
    let cache = refs().join("tiktoken-cache");
    let mut child = Command::new(&python)
        .args(["-I", "-c", PY, encoding.name(), file.to_str().unwrap()])
        .env("TIKTOKEN_CACHE_DIR", &cache)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin: String = inputs.iter().map(|s| format!("x{}\n", s.bytes().map(|b| format!("{b:02x}")).collect::<String>())).collect();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "tiktoken failed");
    let rows: Vec<String> = String::from_utf8(out.stdout).unwrap().split('\n').map(str::to_string).collect();
    assert_eq!(rows.len(), inputs.len());
    let (mut tokens, mut bad) = (0usize, Vec::new());
    for (text, row) in inputs.iter().zip(&rows) {
        let (a, b) = row.split_once('|').unwrap();
        let (want_ord, want_sp) = (parse(a), parse(b));
        tokens += want_ord.len();
        let got_ord = enc.encode_ordinary(text);
        let got_sp = enc.encode_with_special(text);
        if got_ord != want_ord || got_sp != want_sp {
            bad.push(format!("{text:?}\n  ours   {got_ord:?}\n  tiktok {want_ord:?}\n  pieces {:?}", encoding.split(text)));
        }
        assert_eq!(enc.decode_bytes(&got_ord).unwrap(), text.as_bytes(), "round trip {text:?}");
    }
    eprintln!("{} {label}: {} / {} texts identical ({} tiktoken tokens)", encoding.name(), inputs.len() - bad.len(), inputs.len(), tokens);
    for b in bad.iter().take(15) {
        eprintln!("DIFF {b}");
    }
    assert!(bad.is_empty(), "{} texts differ", bad.len());
}

#[test]
fn o200k_base_matches_tiktoken() {
    compare(Encoding::O200kBase, corpus(), "corpus");
}

#[test]
fn cl100k_base_matches_tiktoken() {
    compare(Encoding::Cl100kBase, corpus(), "corpus");
}

/// Code points whose general category in a newer Unicode (Python `regex` module) differs
/// from this crate's table, each in three small texts.
fn newer_unicode_texts() -> Vec<String> {
    const SCAN: &str = r#"
import regex, unicodedata, sys
pats = [(k, regex.compile(r'\p{%s}' % k)) for k in ["Lu", "Ll", "Lt", "Lm", "Lo", "M", "N"]]
fold = {"Mn": "M", "Mc": "M", "Me": "M", "Nd": "N", "Nl": "N", "No": "N"}
out = []
for cp in range(0x110000):
    if 0xD800 <= cp <= 0xDFFF: continue
    c = chr(cp); g = unicodedata.category(c); g = fold.get(g, g if g in ("Lu", "Ll", "Lt", "Lm", "Lo") else None)
    t = next((k for k, p in pats if p.match(c)), None)
    if g != t: out.append(str(cp))
sys.stdout.write(" ".join(out))
"#;
    let python = refs().join("json-repair-venv/bin/python");
    let out = Command::new(&python).args(["-I", "-c", SCAN]).output().unwrap();
    assert!(out.status.success(), "category scan failed");
    let cps: Vec<char> = String::from_utf8(out.stdout).unwrap().split_whitespace().filter_map(|x| char::from_u32(x.parse().unwrap())).collect();
    assert!(cps.len() > 1000, "expected many differing code points, got {}", cps.len());
    eprintln!("code points whose category differs in the newer Unicode: {}", cps.len());
    cps.iter().flat_map(|&c| [format!("x{c}y"), format!("{c}{c}{c}"), format!(" {c}a")]).collect()
}

#[test]
fn newer_unicode_code_points_match_tiktoken() {
    if std::env::var_os("STDKIT_SKIP_TIKTOKEN").is_some() {
        return;
    }
    let texts = newer_unicode_texts();
    compare(Encoding::O200kBase, texts.clone(), "newer-Unicode code points");
    compare(Encoding::Cl100kBase, texts, "newer-Unicode code points");
}

#[test]
fn model_names_match_tiktoken() {
    if std::env::var_os("STDKIT_SKIP_TIKTOKEN").is_some() {
        return;
    }
    let names = [
        "gpt-4o", "gpt-4o-mini", "gpt-4o-2024-08-06", "chatgpt-4o-latest", "gpt-4.1", "gpt-4.1-nano", "gpt-4.5-preview",
        "gpt-5", "gpt-5-mini", "gpt-5.1", "o1", "o1-mini", "o3", "o3-pro", "o4-mini", "o4-mini-high", "gpt-4", "gpt-4-turbo",
        "gpt-4-0613", "gpt-3.5-turbo", "gpt-3.5-turbo-16k", "gpt-35-turbo", "gpt-3.5", "text-embedding-3-small",
        "text-embedding-ada-002", "davinci-002", "ft:gpt-4o-mini:org", "ft:gpt-3.5-turbo:x", "gpt-oss-120b", "davinci",
        "text-davinci-003", "gpt2", "claude-opus-5-5", "llama-3", "", "o2",
    ];
    const PY: &str = r#"
import sys, tiktoken.model as m
for n in sys.stdin.read().split("\n")[:-1]:
    try: print(m.encoding_name_for_model(n))
    except KeyError: print("-")
"#;
    let python = refs().join("json-repair-venv/bin/python");
    let mut child = Command::new(&python).args(["-I", "-c", PY]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let input: String = names.iter().map(|n| format!("{n}\n")).collect();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    let theirs: Vec<&str> = out.lines().collect();
    assert_eq!(theirs.len(), names.len());
    for (n, t) in names.iter().zip(theirs) {
        let ours = Encoding::for_model(n).map(Encoding::name);
        let want = Encoding::from_name(t).map(Encoding::name); // encodings not implemented here -> None
        assert_eq!(ours, want, "model {n:?}: tiktoken says {t}");
    }
    eprintln!("model names: {} / {} same as tiktoken", names.len(), names.len());
}

#[test]
fn long_runs_match_tiktoken() {
    compare(Encoding::O200kBase, long_inputs(), "long runs");
    compare(Encoding::Cl100kBase, long_inputs(), "long runs");
}
