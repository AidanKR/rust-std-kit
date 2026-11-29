//! Speed per setting of the comparison test on its corpus, in-process, start-up excluded:
//! ours best of 3, langchain-text-splitters / semchunk in Python best of 3 (tiktoken counts
//! for the token settings in both).
//!
//! `cargo run --release -p stdkit-split --example bench`

#[path = "../tests/common/mod.rs"]
mod common;

use std::hint::black_box;
use std::process::{Command, Stdio};
use std::time::Instant;

use common::*;

const PY_TIME: &str = r#"
import sys, json, time, logging
logging.disable(logging.WARNING)
sys.path.insert(0, sys.argv[1])
import lc_stub, semchunk, tiktoken
base, ch = lc_stub.load(sys.argv[2])
enc = tiktoken.get_encoding("cl100k_base")
TOK = lambda s: len(enc.encode(s))
SEM = lambda size, counter, ov: (lambda t: semchunk.chunk(t, size, counter, memoize=False, overlap=ov or None))
groups = {}
for l in sys.stdin.read().split("\n"):
    if not l: continue
    expr, text = (bytes.fromhex(p).decode() for p in l.split("\t"))
    groups.setdefault(expr, []).append(text)
out = []
for expr, texts in groups.items():
    f = eval(expr)
    run = (lambda: [f(t) for t in texts]) if not hasattr(f, "split_text") else (lambda: [f.split_text(t) for t in texts])
    best = 1e18
    for _ in range(3):
        t0 = time.perf_counter(); run(); best = min(best, (time.perf_counter() - t0) * 1000)
    out.append("%.1f" % best)
print(" ".join(out))
"#;

fn main() {
    let enc = cl100k();
    let corpus = corpus();
    let mut input = String::new();
    let mut ours = Vec::new();
    for st in SETTINGS {
        let texts: Vec<&String> = corpus.iter().filter(|(n, _)| st.corpus.contains(n)).flat_map(|(_, t)| t.iter()).collect();
        let bytes: usize = texts.iter().map(|t| t.len()).sum();
        let best = (0..3)
            .map(|_| {
                let t0 = Instant::now();
                for t in &texts {
                    black_box(common::ours(st.name, t, &enc));
                }
                t0.elapsed().as_secs_f64() * 1000.0
            })
            .fold(f64::MAX, f64::min);
        ours.push((st.name, texts.len(), bytes, best));
        for t in &texts {
            input.push_str(&format!("{}\t{}\n", hex(st.python), hex(t)));
        }
    }
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let site = root().join(".refs/json-repair-venv/lib/python3.12/site-packages");
    let mut child = Command::new(root().join(".refs/json-repair-venv/bin/python"))
        .args(["-I", "-B", "-c", PY_TIME, tests.to_str().unwrap(), site.to_str().unwrap()])
        .env("TIKTOKEN_CACHE_DIR", root().join(".refs/tiktoken-cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut w = child.stdin.take().unwrap();
    let th = std::thread::spawn(move || std::io::Write::write_all(&mut w, input.as_bytes()).unwrap());
    let out = child.wait_with_output().unwrap();
    th.join().unwrap();
    let py: Vec<f64> = String::from_utf8(out.stdout).unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect();
    println!("{:<34} {:>6} {:>9} {:>10} {:>10} {:>7}", "setting", "texts", "MB", "ours ms", "python ms", "x");
    for ((name, n, bytes, t), p) in ours.iter().zip(&py) {
        println!("{name:<34} {n:>6} {:>9.2} {t:>10.1} {p:>10.1} {:>7.1}", *bytes as f64 / 1e6, p / t);
    }
}
