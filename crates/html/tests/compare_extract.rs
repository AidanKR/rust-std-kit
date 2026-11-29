//! Extracts the main content of Mozilla Readability's 130 test pages with npm
//! `@mozilla/readability` 0.6.0 (on jsdom 31.0.1) and Python `trafilatura` 2.4.0 (both run
//! live from `<workspace>/.refs`) and compares word-level F1 of the plain text.
//!
//! * Pages where the two tools agree (F1 ≥ 0.9 with each other): ours must reach F1 ≥ 0.9
//!   with both.
//! * All pages: the count where our text equals Readability's (whitespace collapsed) must
//!   stay at or above [`MIN_SAME_AS_READABILITY`].
//!
//! Words are runs of letters and digits, lower-cased; each Han / kana character is a word.
//! Set `STDKIT_SKIP_HTML_TOOLS=1` to skip; otherwise missing tools fail the test.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MIN_SAME_AS_READABILITY: usize = 130;

fn refs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs")
}

fn unhex(s: &str) -> String {
    let bytes: Vec<u8> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect();
    String::from_utf8(bytes).unwrap()
}

const JS: &str = r#"
const { JSDOM } = require(process.argv[1] + "/jsdom");
const { Readability } = require(process.argv[1] + "/@mozilla/readability");
const fs = require("fs");
const files = fs.readFileSync(0, "utf8").split("\n").filter(l => l.length > 0);
process.stdout.write(files.map(f => {
  const dom = new JSDOM(fs.readFileSync(f, "utf8"), { url: "http://fakehost/test/page.html" });
  const r = new Readability(dom.window.document).parse();
  return Buffer.from(r ? r.textContent : "", "utf8").toString("hex");
}).join("\n"));
"#;

const PY: &str = r#"
import sys, trafilatura
files = [l for l in sys.stdin.read().split("\n") if l]
sys.stdout.write("\n".join((trafilatura.extract(open(f).read()) or "").encode().hex() for f in files))
"#;

fn run(program: &Path, args: &[&str], files: &[PathBuf]) -> Vec<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let stdin: String = files.iter().map(|f| format!("{}\n", f.display())).collect();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    let rows: Vec<String> = String::from_utf8(out.stdout).unwrap().split('\n').map(unhex).collect();
    assert_eq!(rows.len(), files.len());
    rows
}

fn words(s: &str) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut HashMap<String, usize>| {
        if !cur.is_empty() {
            *out.entry(std::mem::take(cur)).or_insert(0) += 1;
        }
    };
    for c in s.chars().flat_map(char::to_lowercase) {
        let cjk = matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}');
        if cjk {
            flush(&mut cur, &mut out);
            *out.entry(c.to_string()).or_insert(0) += 1;
        } else if c.is_alphanumeric() {
            cur.push(c);
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

fn f1(a: &str, b: &str) -> f64 {
    let (wa, wb) = (words(a), words(b));
    let (na, nb): (usize, usize) = (wa.values().sum(), wb.values().sum());
    if na == 0 && nb == 0 {
        return 1.0;
    }
    let overlap: usize = wa.iter().map(|(k, &n)| n.min(*wb.get(k).unwrap_or(&0))).sum();
    if overlap == 0 {
        return 0.0;
    }
    let (p, r) = (overlap as f64 / nb as f64, overlap as f64 / na as f64);
    2.0 * p * r / (p + r)
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn readability_and_trafilatura_pages() {
    if std::env::var_os("STDKIT_SKIP_HTML_TOOLS").is_some() {
        return;
    }
    let modules = refs().join("npm-html/node_modules");
    let python = refs().join("json-repair-venv/bin/python");
    assert!(modules.join("jsdom").is_dir() && python.exists(), "readability / trafilatura not found under {:?}", refs());
    let dir = refs().join("readability/test/test-pages");
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{dir:?}: {e}"))
        .map(|e| e.unwrap().path().join("source.html"))
        .collect();
    pages.sort();
    let rd = run(Path::new("node"), &["-e", JS, modules.to_str().unwrap()], &pages);
    let tf = run(&python, &["-I", "-c", PY], &pages);
    let (mut agreed, mut same, mut sum_rd, mut sum_tf, mut bad) = (0, 0, 0.0, 0.0, Vec::new());
    for ((page, r), t) in pages.iter().zip(&rd).zip(&tf) {
        let ours = stdkit_html::extract(&std::fs::read_to_string(page).unwrap()).map(|a| a.text).unwrap_or_default();
        let name = page.parent().unwrap().file_name().unwrap().to_string_lossy().to_string();
        let (with_rd, with_tf) = (f1(r, &ours), f1(t, &ours));
        sum_rd += with_rd;
        sum_tf += with_tf;
        if collapse(r) == collapse(&ours) {
            same += 1;
        }
        if f1(r, t) >= 0.9 {
            agreed += 1;
            if with_rd < 0.9 || with_tf < 0.9 {
                bad.push(format!("{name}: F1 with readability {with_rd:.3}, with trafilatura {with_tf:.3}"));
            }
        }
    }
    let n = pages.len() as f64;
    eprintln!(
        "pages {}, tools agree on {agreed}, ours F1 >= 0.9 with both on {}; same text as readability {same}; mean F1 readability {:.4}, trafilatura {:.4}",
        pages.len(),
        agreed - bad.len(),
        sum_rd / n,
        sum_tf / n
    );
    for b in &bad {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty());
    assert!(same >= MIN_SAME_AS_READABILITY, "same text as readability on {same} pages");
}
