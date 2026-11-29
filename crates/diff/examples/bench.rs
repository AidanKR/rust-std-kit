//! Speed on the comparison corpus (history + edited test pages), in-process, start-up excluded:
//! our diff vs `difflib` / jsdiff / diff-match-patch (line mode), our apply vs jsdiff
//! `applyPatch`, and our apply on each fault kind.
//!
//! `cargo run --release -p stdkit-diff --example bench`

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Instant;

use common::*;

fn best_of<F: FnMut()>(runs: usize, mut f: F) -> f64 {
    (0..runs)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .fold(f64::MAX, f64::min)
}

const JS: &str = r#"
const Diff = require(process.argv[1] + "/diff");
const DMP = require(process.argv[1] + "/diff-match-patch");
const fs = require("fs");
const un = s => Buffer.from(s, "hex").toString("utf8");
const rows = fs.readFileSync(0, "utf8").split("\n").filter(x => x).map(l => l.split("\t").map(un));
const best = f => { let b = Infinity; for (let i = 0; i < 5; i++) { const t = process.hrtime.bigint(); f(); b = Math.min(b, Number(process.hrtime.bigint() - t) / 1e6); } return b; };
const diffs = rows.map(([a, b]) => Diff.createTwoFilesPatch("a/f", "b/f", a, b, "", "", { context: 3 }));
const dmp = new DMP();
const out = {
  diff: best(() => rows.forEach(([a, b]) => Diff.createTwoFilesPatch("a/f", "b/f", a, b, "", "", { context: 3 }))),
  dmp_lines: best(() => rows.forEach(([a, b]) => { const c = dmp.diff_linesToChars_(a, b); const d = dmp.diff_main(c.chars1, c.chars2, false); dmp.diff_charsToLines_(d, c.lineArray); })),
  apply: best(() => rows.forEach(([a], i) => Diff.applyPatch(a, diffs[i]))),
};
console.log(JSON.stringify(out));
"#;

const PY: &str = r#"
import sys, time, difflib
rows = [tuple(bytes.fromhex(x).decode() for x in l.split("\t")) for l in sys.stdin.read().split("\n") if l]
def best(f):
    b = 1e18
    for _ in range(5):
        t = time.perf_counter(); f(); b = min(b, (time.perf_counter() - t) * 1000)
    return b
def run():
    for a, b in rows:
        list(difflib.unified_diff(a.splitlines(True), b.splitlines(True), "a/f", "b/f", n=3))
print('{"difflib": %.1f}' % best(run))
"#;

fn main() {
    let mut pairs = history();
    pairs.extend(synthetic());
    let bytes: usize = pairs.iter().map(|p| p.old.len() + p.new.len()).sum();
    println!("pairs {}, {:.1} MB", pairs.len(), bytes as f64 / 1e6);
    let opts = stdkit_diff::DiffOptions { old_name: "a/f", new_name: "b/f", ..Default::default() };
    let ours_diff = best_of(5, || {
        for p in &pairs {
            std::hint::black_box(stdkit_diff::unified_diff(&p.old, &p.new, &opts));
        }
    });
    let diffs: Vec<String> = pairs.iter().map(|p| stdkit_diff::unified_diff(&p.old, &p.new, &opts)).collect();
    let ours_apply = best_of(5, || {
        for (p, d) in pairs.iter().zip(&diffs) {
            std::hint::black_box(stdkit_diff::apply(&p.old, d).unwrap());
        }
    });
    let rows: Vec<String> = pairs.iter().map(|p| format!("{}\t{}", hex(&p.old), hex(&p.new))).collect();
    let js = batch("node".as_ref(), &["-e", JS, node_modules().to_str().unwrap()], &[rows.join("\n")]);
    let py = batch(&python(), &["-I", "-c", PY], &[rows.join("\n")]);
    println!("ours diff {ours_diff:.1} ms, apply {ours_apply:.1} ms");
    println!("jsdiff + diff-match-patch {}", js[0]);
    println!("python {}", py[0]);
    let t = Tmp::new("bench");
    let base: Vec<String> = pairs.iter().map(|p| git_diff(&t, &p.old, &p.new, false)).collect();
    for f in FAULTS {
        let faulty: Vec<String> = base.iter().map(|d| perturb(d, f)).collect();
        let ms = best_of(3, || {
            for (p, d) in pairs.iter().zip(&faulty) {
                let _ = std::hint::black_box(stdkit_diff::apply(&p.old, d));
            }
        });
        println!("ours apply, fault {f:?}: {ms:.1} ms");
    }
}
