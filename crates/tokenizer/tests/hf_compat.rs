//! Token ids against Hugging Face `tokenizers` 0.23.3 on the same inputs, using the
//! real `tokenizer.json` files in `<workspace>/.refs/tokenizers/hf/<model>/`.
//!
//! Missing files or tools fail the test unless `STDKIT_SKIP_HF=1` is set.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use stdkit_tokenizer::HfTokenizer;

fn refs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs")
}

const PY: &str = r#"
import sys
from tokenizers import Tokenizer
tok = Tokenizer.from_file(sys.argv[1])
out = []
for line in sys.stdin.read().split("\n"):
    if not line: continue
    t = bytes.fromhex(line[1:]).decode("utf-8")
    a = tok.encode(t, add_special_tokens=False).ids
    b = tok.encode(t, add_special_tokens=True).ids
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

fn corpus(specials: &[&str]) -> Vec<String> {
    let mut c: Vec<String> = [
        "", " ", "  ", "\n", "\n\n", " \n ", "\r\n", "\t\t x", "Hello, world!", "Hello world's  end\n\n x", " leading space",
        "I'm here, you're there, they've gone, we'll see, he'd know, it's ok", "I'M HERE YOU'RE", "'s 't 'S 'T 'ſ",
        "12345 1234567 3.14159 -42 1e10 0x1F", "camelCaseIdentifier HTTPServer getHTTPResponse iPhone",
        "fn main() {\n    println!(\"hi\");\n}\n", "    indented\n\ttabbed\n", "a  b   c    d", "x\n\n\ny",
        "안녕하세요, 세계! 한국어 토큰 계산", "日本語のテキストです。", "中文文本，标点。", "Ünïcödé çàfé naïve",
        "Привет, мир! Это тест.", "مرحبا بالعالم", "שלום עולם", "नमस्ते दुनिया", "ไทย ภาษา", "Ελληνικά κείμενο",
        "e\u{301}cole cafe\u{301} \u{1100}\u{1161}\u{11a8} \u{212b} A\u{30a}\u{323}", "😀😃😄 👍🏽 👨‍👩‍👧",
        "path/to/file.txt //comment\n/", "a\u{a0}b\u{2003}c\u{3000}d", "\u{2028}\u{2029}\u{85}", "https://example.com/a?b=c&d=e#f",
        "$$$ ### @@@ !!! ???", "...,,,;;;:::", "ALLCAPSWORDWITHNOSPACESATALL", "١٢٣٤٥ ௧௨௩", "Ⅻ ⅻ ½ ²³", "ǅungla ǈ",
        "\u{0}\u{1}\u{7f}", "▁already▁metaspace", "<0x41> <unk>", "\u{fffd}\u{feff}x",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for s in specials {
        c.push(s.to_string());
        c.push(format!("a{s}b"));
        c.push(format!("{s} x {s}\n  y"));
        c.push(format!("  {s}  "));
    }
    c.push("abc ".repeat(300));
    c.push("A".repeat(1000));
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut pool: Vec<String> = [
        "a", "Z", "é", "e\u{301}", "한", "日", "\u{301}", "\u{903}", "٣", "½", " ", "  ", "\n", "\r", "\t", "\u{a0}", "'", "s", "S",
        "ſ", "ll", "/", ".", ",", "-", "😀", "\u{200d}", "0", "9", "_", "\"", "▁",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    pool.extend(specials.iter().map(|s| s.to_string()));
    for _ in 0..1500 {
        let n = rng.below(30);
        c.push((0..n).map(|_| pool[rng.below(pool.len())].as_str()).collect());
    }
    for _ in 0..1000 {
        let n = 1 + rng.below(10);
        c.push((0..n).filter_map(|_| char::from_u32(rng.below(0x110000) as u32)).collect());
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

fn compare(model: &str, specials: &[&str]) {
    compare_inputs(model, corpus(specials), "corpus");
}

fn compare_inputs(model: &str, inputs: Vec<String>, label: &str) {
    if std::env::var_os("STDKIT_SKIP_HF").is_some() {
        return;
    }
    let file = refs().join(format!("tokenizers/hf/{model}/tokenizer.json"));
    let python = refs().join("json-repair-venv/bin/python");
    assert!(file.exists() && python.exists(), "missing {file:?} or {python:?} (set STDKIT_SKIP_HF=1 to skip)");
    let tok = HfTokenizer::from_file(&file).unwrap_or_else(|e| panic!("{model}: {e}"));
    let mut child = Command::new(&python)
        .args(["-I", "-c", PY, file.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin: String = inputs.iter().map(|s| format!("x{}\n", s.bytes().map(|b| format!("{b:02x}")).collect::<String>())).collect();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "tokenizers failed");
    let rows: Vec<String> = String::from_utf8(out.stdout).unwrap().split('\n').map(str::to_string).collect();
    assert_eq!(rows.len(), inputs.len());
    let (mut tokens, mut bad) = (0usize, Vec::new());
    for (text, row) in inputs.iter().zip(&rows) {
        let (a, b) = row.split_once('|').unwrap();
        let (want_plain, want_special) = (parse(a), parse(b));
        tokens += want_plain.len();
        let (got_plain, got_special) = (tok.encode(text, false), tok.encode(text, true));
        if got_plain != want_plain || got_special != want_special {
            bad.push(format!("{text:?}\n  ours {got_plain:?} / {got_special:?}\n  hf   {want_plain:?} / {want_special:?}"));
        }
    }
    eprintln!("{model} {label}: {} / {} texts identical ({} HF tokens)", inputs.len() - bad.len(), inputs.len(), tokens);
    for b in bad.iter().take(12) {
        eprintln!("DIFF {b}");
    }
    assert!(bad.is_empty(), "{model}: {} texts differ", bad.len());
}

#[test]
fn qwen2_5_matches_hf_tokenizers() {
    compare("qwen2.5-7b", &["<|endoftext|>", "<|im_start|>", "<|im_end|>", "<tool_call>", "<|fim_middle|>"]);
}

#[test]
fn mistral_v0_3_matches_hf_tokenizers() {
    compare("mistral-7b-v0.3", &["<s>", "</s>", "[INST]", "[/INST]", "[TOOL_CALLS]", "<unk>"]);
}

#[test]
fn phi_3_5_matches_hf_tokenizers() {
    compare("phi-3.5-mini", &["<s>", "</s>", "<|user|>", "<|assistant|>", "<|end|>", "<|endoftext|>", "<unk>"]);
}

/// Code points whose category differs in a newer Unicode (Python `regex`), and every code point
/// with a canonical decomposition or a combining class (NFC inputs), each in small texts.
fn unicode_edge_texts() -> Vec<String> {
    const SCAN: &str = r#"
import regex, unicodedata, sys
pats = [(k, regex.compile(r'\p{%s}' % k)) for k in ["Lu", "Ll", "Lt", "Lm", "Lo", "M", "N"]]
fold = {"Mn": "M", "Mc": "M", "Me": "M", "Nd": "N", "Nl": "N", "No": "N"}
out = []
for cp in range(0x110000):
    if 0xD800 <= cp <= 0xDFFF: continue
    c = chr(cp); g = unicodedata.category(c); g = fold.get(g, g if g in ("Lu", "Ll", "Lt", "Lm", "Lo") else None)
    t = next((k for k, p in pats if p.match(c)), None)
    d = unicodedata.decomposition(c)
    if g != t or (d and not d.startswith("<")) or unicodedata.combining(c): out.append(str(cp))
sys.stdout.write(" ".join(out))
"#;
    let python = refs().join("json-repair-venv/bin/python");
    let out = Command::new(&python).args(["-I", "-c", SCAN]).output().unwrap();
    assert!(out.status.success(), "scan failed");
    let cps: Vec<char> = String::from_utf8(out.stdout).unwrap().split_whitespace().filter_map(|x| char::from_u32(x.parse().unwrap())).collect();
    assert!(cps.len() > 20000, "expected many code points, got {}", cps.len());
    cps.iter()
        .flat_map(|&c| [format!("x{c}y"), format!("{c}{c}{c}"), format!(" {c}a"), format!("a{c}\u{301}\u{323}")])
        .collect()
}

#[test]
fn unicode_edges_match_hf_tokenizers() {
    if std::env::var_os("STDKIT_SKIP_HF").is_some() {
        return;
    }
    let texts = unicode_edge_texts();
    for model in ["qwen2.5-7b", "mistral-7b-v0.3", "phi-3.5-mini"] {
        compare_inputs(model, texts.clone(), "Unicode edge code points");
    }
}

#[test]
fn long_runs_match_hf_tokenizers() {
    for model in ["qwen2.5-7b", "mistral-7b-v0.3", "phi-3.5-mini"] {
        compare_inputs(model, long_inputs(), "long runs");
    }
}
