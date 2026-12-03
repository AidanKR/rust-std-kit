//! Times one long word (a run of one character, no split points) per tokenizer
//! against Python `tiktoken` 0.14.0 and Hugging Face `tokenizers` 0.23.3, and checks
//! the token ids are equal. A quadratic merge loop takes seconds here; cases of up to
//! 100,000 chars must finish in under 1 s.
//!
//! `cargo run --release -p stdkit-tokenizer --example long_runs [-- <case>...]`
//! where a case is `o200k:a:100000`, `cl100k:space:1000000`, `qwen:a:100000`, ...
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use stdkit_tokenizer::{Encoding, HfTokenizer, Tiktoken};

const DEFAULT: &[&str] = &[
    "o200k:a:100000",
    "cl100k:space:100000",
    "qwen:a:100000",
    "o200k:a:1000000",
    "cl100k:space:1000000",
    "cl100k:digit:1000000",
    "qwen:a:1000000",
    "mistral:a:100000",
    "mistral:a:1000000",
];

const PY: &str = r#"
import sys, os, time
kind, path = sys.argv[1], sys.argv[2]
text = sys.stdin.buffer.read().decode("utf-8")
if kind in ("o200k", "cl100k"):
    os.environ["TIKTOKEN_CACHE_DIR"] = path
    import tiktoken
    enc = tiktoken.get_encoding(kind + "_base")
    f = lambda: enc.encode_ordinary(text)
else:
    from tokenizers import Tokenizer
    tok = Tokenizer.from_file(path)
    f = lambda: tok.encode(text, add_special_tokens=False).ids
t = time.perf_counter(); ids = f(); dt = time.perf_counter() - t
print(dt, ",".join(map(str, ids)))
"#;

fn main() {
    let refs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs");
    let cache = refs.join("tiktoken-cache");
    let hf = |m: &str| refs.join(format!("tokenizers/hf/{m}/tokenizer.json"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cases: Vec<String> = if args.is_empty() { DEFAULT.iter().map(|s| s.to_string()).collect() } else { args };
    println!("{:24} {:>10} {:>10} {:>9}  equal", "case", "stdkit", "python", "tokens");
    for case in cases {
        let mut it = case.split(':');
        let (kind, ch, n) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap().parse::<usize>().unwrap());
        let unit = match ch {
            "space" => " ",
            "digit" => "7",
            other => other,
        };
        let text = unit.repeat(n);
        let (secs, ids, path): (f64, Vec<u32>, PathBuf) = match kind {
            "o200k" | "cl100k" => {
                let e = if kind == "o200k" { Encoding::O200kBase } else { Encoding::Cl100kBase };
                let enc = Tiktoken::load_from_dir(e, &cache).unwrap();
                let t = Instant::now();
                let ids = enc.encode_ordinary(&text);
                (t.elapsed().as_secs_f64(), ids, cache.clone())
            }
            model => {
                let name = match model {
                    "qwen" => "qwen2.5-7b",
                    "mistral" => "mistral-7b-v0.3",
                    "phi" => "phi-3.5-mini",
                    _ => panic!("unknown case {case}"),
                };
                let tok = HfTokenizer::from_file(hf(name)).unwrap();
                let t = Instant::now();
                let ids = tok.encode(&text, false);
                (t.elapsed().as_secs_f64(), ids, hf(name))
            }
        };
        let mut child = Command::new(refs.join("json-repair-venv/bin/python3"))
            .args(["-I", "-c", PY, kind, path.to_str().unwrap()])
            .env("TOKENIZERS_PARALLELISM", "false")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let py = String::from_utf8(out.stdout).unwrap();
        let (py_secs, py_ids) = py.trim_end().split_once(' ').unwrap_or((py.trim_end(), ""));
        let ours = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        let equal = py_ids == ours;
        let py_secs: f64 = py_secs.parse().unwrap();
        println!("{case:24} {:>9.3}s {:>9.3}s {:>9}  {equal}", secs, py_secs, ids.len());
        assert!(equal, "{case}: token ids differ from the Python tool");
        // regression guard (release build): the quadratic merge took 10.5 s on o200k:a:100000
        assert!(n > 100_000 || secs < 1.0, "{case}: {secs:.3}s, expected under 1 s for a 100,000-char word");
    }
}
