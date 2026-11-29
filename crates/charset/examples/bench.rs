//! Speed on the comparison cases (`STDKIT_CHARSET_PER` samples, default 10), in-process,
//! start-up excluded, best of 3: our `detect` vs chardet 7.7.0, charset-normalizer 3.5.3
//! (`from_bytes(...).best()`) and jschardet 4.1.0.
//!
//! `cargo run --release -p stdkit-charset --example bench`

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn run(program: &Path, args: &[&str], stdin: &str) -> String {
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut w = child.stdin.take().unwrap();
    let text = stdin.to_string();
    let t = std::thread::spawn(move || w.write_all(text.as_bytes()).unwrap());
    let out = child.wait_with_output().unwrap();
    t.join().unwrap();
    String::from_utf8(out.stdout).unwrap()
}

const PY: &str = r#"
import sys, json, time, chardet, charset_normalizer
data = [bytes.fromhex(json.loads(l)["bytes"]) for l in sys.stdin if l.strip()]
def best(f):
    b = 1e18
    for _ in range(3):
        t = time.perf_counter(); f(); b = min(b, (time.perf_counter() - t) * 1000)
    return b
print("chardet=%.1f charset_normalizer=%.1f" % (best(lambda: [chardet.detect(d) for d in data]), best(lambda: [charset_normalizer.from_bytes(d).best() for d in data])))
"#;

const JS: &str = r#"
const j = require(process.argv[1] + "/jschardet"); const fs = require("fs");
const data = fs.readFileSync(0, "utf8").split("\n").filter(x => x).map(l => Buffer.from(JSON.parse(l).bytes, "hex"));
let b = Infinity;
for (let i = 0; i < 3; i++) { const t = process.hrtime.bigint(); data.forEach(d => j.detect(d)); b = Math.min(b, Number(process.hrtime.bigint() - t) / 1e6); }
console.log("jschardet=" + b.toFixed(1));
"#;

fn main() {
    let py = root().join(".refs/json-repair-venv/bin/python");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/gen_cases.py");
    let per = std::env::var("STDKIT_CHARSET_PER").unwrap_or_else(|_| "10".into());
    let cases = run(&py, &["-I", "-B", script.to_str().unwrap(), root().join(".refs/readability/test/test-pages").to_str().unwrap(), &per], "");
    let data: Vec<Vec<u8>> = cases
        .lines()
        .map(|l| {
            let h = l.split("\"bytes\": \"").nth(1).unwrap().split('"').next().unwrap();
            (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect()
        })
        .collect();
    let bytes: usize = data.iter().map(Vec::len).sum();
    let ours = (0..3)
        .map(|_| {
            let t = Instant::now();
            for d in &data {
                std::hint::black_box(stdkit_charset::detect(d));
            }
            t.elapsed().as_secs_f64() * 1000.0
        })
        .fold(f64::MAX, f64::min);
    println!("cases {}, {:.2} MB", data.len(), bytes as f64 / 1e6);
    println!("ours={ours:.1} ms");
    println!("{}", run(&py, &["-I", "-B", "-c", PY], &cases).trim());
    println!("{}", run("node".as_ref(), &["-e", JS, root().join(".refs/npm-charset/node_modules").to_str().unwrap()], &cases).trim());
}
