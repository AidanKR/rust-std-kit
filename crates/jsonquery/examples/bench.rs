//! Speed, in-process, start-up excluded, best of 3:
//! (1) the 4000 random (document, query) cases of the comparison tests, parse + evaluate;
//! (2) three queries each on one 20,000-record document (parsed once, not timed).
//! JMESPath vs Python `jmespath` 1.1.0; JSONPath vs `python-jsonpath` 2.2.2 (strict) and
//! npm `jsonpath-plus` 11.3.0 (given its own filter syntax `?(...)`).
//!
//! `cargo run --release -p stdkit-jsonquery --example bench`

#[path = "../tests/common/mod.rs"]
mod common;

use std::hint::black_box;
use std::time::Instant;

use common::*;
use stdkit_jsonquery::{JmesPath, JsonPath};

fn best<F: FnMut()>(mut f: F) -> f64 {
    (0..3)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .fold(f64::MAX, f64::min)
}

const PY: &str = r#"
import sys, json, time, jmespath, jsonpath
rows = [bytes.fromhex(x).decode() for x in sys.stdin.read().split("\n") if x]
n = int(rows[0]); jm = [(json.loads(rows[1 + 2*k]), rows[2 + 2*k]) for k in range(n)]
rest = rows[1 + 2*n:]
m = int(rest[0]); jp = [(json.loads(rest[1 + 2*k]), rest[2 + 2*k]) for k in range(m)]
big = json.loads(rest[1 + 2*m]); bq = rest[2 + 2*m:]
env = jsonpath.JSONPathEnvironment(strict=True)
def best(f):
    b = 1e18
    for _ in range(3):
        t = time.perf_counter(); f(); b = min(b, (time.perf_counter() - t) * 1000)
    return b
def run_jm():
    for d, x in jm:
        try: jmespath.compile(x).search(d)
        except Exception: pass
def run_jp():
    for d, q in jp:
        try: env.findall(q, d)
        except Exception: pass
out = {"jmespath_random": best(run_jm), "jsonpath_random": best(run_jp)}
jexprs, pexprs = bq[:3], bq[3:]
for i, x in enumerate(jexprs):
    c = jmespath.compile(x); out["jmes_big_%d" % i] = best(lambda: c.search(big))
for i, q in enumerate(pexprs):
    c = env.compile(q); out["path_big_%d" % i] = best(lambda: c.findall(big))
print(" ".join("%s=%.1f" % kv for kv in out.items()))
"#;

const JS: &str = r#"
const { JSONPath } = require(process.argv[1] + "/jsonpath-plus");
const fs = require("fs");
const rows = fs.readFileSync(0, "utf8").split("\n").slice(0, -1).map(x => Buffer.from(x, "hex").toString("utf8"));
const big = JSON.parse(rows[0]); const qs = rows.slice(1);
const best = f => { let b = Infinity; for (let i = 0; i < 3; i++) { const t = process.hrtime.bigint(); f(); b = Math.min(b, Number(process.hrtime.bigint() - t) / 1e6); } return b; };
console.log(qs.map((q, i) => "path_big_" + i + "=" + best(() => JSONPath({ path: q, json: big, wrap: true })).toFixed(1)).join(" "));
"#;

const JMES_BIG: [&str; 3] = ["[?id > `1`].name", "[*].tags[0]", "length([?contains(keys(@), 'name')])"];
const PATH_BIG: [&str; 3] = ["$[?@.id > 1].name", "$..name", "$[*].tags[0]"];
/// The same queries in jsonpath-plus's own filter syntax.
const PATH_BIG_PLUS: [&str; 3] = ["$[?(@.id > 1)].name", "$..name", "$[*].tags[0]"];

fn main() {
    let mut rng = Rng::new(3);
    let jm: Vec<(String, String)> = (0..4000).map(|_| (doc(&mut rng, 4), jmes(&mut rng, 3))).collect();
    let mut rng = Rng::new(5);
    let jp: Vec<(String, String)> = (0..4000).map(|_| (doc(&mut rng, 4), jsonpath(&mut rng, true))).collect();
    let mut rng = Rng::new(21);
    let records: Vec<String> = (0..20000).map(|i| format!("{{\"id\":{},\"name\":\"n{i}\",\"tags\":{},\"x\":{}}}", i % 7, doc(&mut rng, 1), doc(&mut rng, 2))).collect();
    let big_text = format!("[{}]", records.join(","));

    let jm_docs: Vec<(stdkit_json::Value, &str)> = jm.iter().map(|(d, x)| (stdkit_json::from_str(d).unwrap(), x.as_str())).collect();
    let jp_docs: Vec<(stdkit_json::Value, &str)> = jp.iter().map(|(d, q)| (stdkit_json::from_str(d).unwrap(), q.as_str())).collect();
    let big = stdkit_json::from_str(&big_text).unwrap();
    let mut ours = vec![
        ("jmespath_random".to_string(), best(|| jm_docs.iter().for_each(|(d, x)| drop(black_box(JmesPath::compile(x).and_then(|e| e.search(d))))))),
        ("jsonpath_random".to_string(), best(|| jp_docs.iter().for_each(|(d, q)| drop(black_box(JsonPath::parse(q).map(|p| p.query(d).len())))))),
    ];
    for (i, x) in JMES_BIG.iter().enumerate() {
        let c = JmesPath::compile(x).unwrap();
        ours.push((format!("jmes_big_{i}"), best(|| drop(black_box(c.search(&big))))));
    }
    for (i, q) in PATH_BIG.iter().enumerate() {
        let c = JsonPath::parse(q).unwrap();
        ours.push((format!("path_big_{i}"), best(|| { black_box(c.query(&big).len()); })));
    }

    let mut input = vec![hex(&jm.len().to_string())];
    for (d, x) in &jm {
        input.push(hex(d));
        input.push(hex(x));
    }
    input.push(hex(&jp.len().to_string()));
    for (d, q) in &jp {
        input.push(hex(d));
        input.push(hex(q));
    }
    input.push(hex(&big_text));
    input.extend(JMES_BIG.iter().chain(&PATH_BIG).map(|s| hex(s)));
    let py = batch(&python(), &["-I", "-c", PY], &[input.join("\n")]);
    let js_in: Vec<String> = std::iter::once(hex(&big_text)).chain(PATH_BIG_PLUS.iter().map(|s| hex(s))).collect();
    let js = batch("node".as_ref(), &["-e", JS, node_modules().to_str().unwrap()], &[js_in.join("\n")]);
    println!("big document: {} records, {:.1} MB", records.len(), big_text.len() as f64 / 1e6);
    println!("ours (ms): {}", ours.iter().map(|(n, t)| format!("{n}={t:.1}")).collect::<Vec<_>>().join(" "));
    println!("python (ms): {}", py[0]);
    println!("jsonpath-plus (ms): {}", js[0]);
}
