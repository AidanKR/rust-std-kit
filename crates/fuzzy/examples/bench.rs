//! Speed on the comparison corpus, in-process, start-up excluded, best of 3:
//! scorers on 3009 pairs vs rapidfuzz 3.14.6 (compiled), `extract` (200 queries × 1000
//! choices) vs `process.extract`, and `fuse_search` (299 queries × 2000 items) vs fuse.js.
//!
//! `cargo run --release -p stdkit-fuzzy --example bench`

#[path = "../tests/common/mod.rs"]
mod common;

use std::hint::black_box;
use std::time::Instant;

use common::*;
use stdkit_fuzzy as fz;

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
import sys, time
from rapidfuzz import fuzz, process
from rapidfuzz.distance import Levenshtein, JaroWinkler
rows = [bytes.fromhex(x).decode() for x in sys.stdin.read().split("\n") if x]
n = int(rows[0]); pairs = [tuple(r.split("\t")) for r in rows[1:1 + n]]
m = int(rows[1 + n]); choices = rows[2 + n:2 + n + m]; queries = rows[2 + n + m:]
def best(f):
    b = 1e18
    for _ in range(3):
        t = time.perf_counter(); f(); b = min(b, (time.perf_counter() - t) * 1000)
    return b
out = {}
for name, s in [("ratio", fuzz.ratio), ("partial_ratio", fuzz.partial_ratio), ("token_set_ratio", fuzz.token_set_ratio), ("WRatio", fuzz.WRatio), ("Levenshtein", Levenshtein.distance), ("JaroWinkler", JaroWinkler.similarity)]:
    out[name] = best(lambda: [s(a, b) for a, b in pairs])
out["extract"] = best(lambda: [process.extract(q, choices, limit=5) for q in queries])
print(" ".join("%s=%.1f" % kv for kv in out.items()))
"#;

const JS: &str = r#"
const Fuse = require(process.argv[1] + "/fuse.js");
const fs = require("fs");
const rows = fs.readFileSync(0, "utf8").split("\n").slice(0, -1).map(x => Buffer.from(x, "hex").toString("utf8"));
const n = +rows[0]; const items = rows.slice(1, 1 + n); const qs = rows.slice(1 + n);
let b = Infinity;
for (let k = 0; k < 3; k++) { const t = process.hrtime.bigint(); const f = new Fuse(items, { includeScore: true }); qs.forEach(q => f.search(q)); b = Math.min(b, Number(process.hrtime.bigint() - t) / 1e6); }
console.log("fuse.js=" + b.toFixed(1));
"#;

fn main() {
    let pairs = pairs();
    let lines = page_lines();
    let mut rng = Rng::new(7);
    let choices: Vec<String> = (0..1000).map(|_| lines[rng.below(lines.len())].chars().take(120).collect()).collect();
    let queries: Vec<String> = (0..200)
        .map(|k| {
            let c = &choices[rng.below(choices.len())];
            if k % 2 == 0 { typo(c, &mut rng) } else { reword(c, &mut rng) }
        })
        .collect();
    type Score = fn(&str, &str) -> f64;
    let scorers: [(&str, Score); 6] = [
        ("ratio", fz::ratio),
        ("partial_ratio", fz::partial_ratio),
        ("token_set_ratio", fz::token_set_ratio),
        ("WRatio", fz::wratio),
        ("Levenshtein", |a, b| fz::levenshtein(a, b) as f64),
        ("JaroWinkler", fz::jaro_winkler),
    ];
    let mut ours = Vec::new();
    for (name, s) in scorers {
        ours.push((name, best(|| pairs.iter().for_each(|(a, b)| { black_box(s(a, b)); }))));
    }
    ours.push(("extract", best(|| queries.iter().for_each(|q| drop(black_box(fz::extract(q, &choices)))))));
    let mut input = vec![hex(&pairs.len().to_string())];
    input.extend(pairs.iter().map(|(a, b)| hex(&format!("{a}\t{b}"))));
    input.push(hex(&choices.len().to_string()));
    input.extend(choices.iter().chain(&queries).map(|s| hex(s)));
    let py = batch(&python(), &["-I", "-c", PY], &[input.join("\n")]);
    println!("ours (ms): {}", ours.iter().map(|(n, t)| format!("{n}={t:.1}")).collect::<Vec<_>>().join(" "));
    println!("rapidfuzz (ms): {}", py[0]);

    let mut rng = Rng::new(11);
    let items: Vec<String> = (0..2000).map(|_| lines[rng.below(lines.len())].chars().take(300).collect()).collect();
    let fq: Vec<String> = fuse_queries(&lines, &mut rng);
    let t = best(|| fq.iter().for_each(|q| drop(black_box(fz::fuse_search(&items, q, &Default::default())))));
    let mut input = vec![hex(&items.len().to_string())];
    input.extend(items.iter().chain(&fq).map(|s| hex(s)));
    let js = batch("node".as_ref(), &["-e", JS, node_modules().to_str().unwrap()], &[input.join("\n")]);
    println!("fuse ({} queries x {} items): ours={t:.1} {}", fq.len(), items.len(), js[0]);
}
