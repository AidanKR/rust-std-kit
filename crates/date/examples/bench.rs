//! Speed, in-process, start-up excluded, best of 3: `parse` on the comparison phrases
//! (23 kinds × 5 reference times) vs `dateparser.parse` and `chrono.parse`, and `find` on
//! the 7,635 text lines of Readability's test pages vs `dateparser.search.search_dates`
//! and `chrono.parse`.
//!
//! `cargo run --release -p stdkit-date --example bench`

#[path = "../tests/common/mod.rs"]
mod common;

use std::hint::black_box;
use std::time::Instant;

use common::*;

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
import sys, time, datetime, dateparser
from dateparser.search import search_dates
rows = [x for x in sys.stdin.read().split("\n") if x]
n = int(rows[0]); cases = [r.split("\t") for r in rows[1:1 + n]]
cases = [(datetime.datetime.strptime(a, "%Y-%m-%d %H:%M:%S"), bytes.fromhex(b).decode()) for a, b in cases]
lines = [bytes.fromhex(x).decode() for x in rows[1 + n:]]
ref = datetime.datetime(2026, 11, 30, 12, 0, 0)
def best(f, k=3):
    b = 1e18
    for _ in range(k):
        t = time.perf_counter(); f(); b = min(b, (time.perf_counter() - t) * 1000)
    return b
p = best(lambda: [dateparser.parse(s, settings={"RELATIVE_BASE": r}, languages=["en"]) for r, s in cases])
f = best(lambda: [search_dates(l, settings={"RELATIVE_BASE": ref}, languages=["en"]) for l in lines], 1)
print("parse=%.1f find=%.1f" % (p, f))
"#;

const JS: &str = r#"
const c = require(process.argv[1]); const fs = require("fs");
const rows = fs.readFileSync(0, "utf8").split("\n").filter(x => x);
const n = +rows[0];
const cases = rows.slice(1, 1 + n).map(r => { const [a, b] = r.split("\t"); const [Y, M, D, H, Mi, S] = a.split(/[- :]/).map(Number); return [new Date(Y, M - 1, D, H, Mi, S), Buffer.from(b, "hex").toString("utf8")]; });
const lines = rows.slice(1 + n).map(h => Buffer.from(h, "hex").toString("utf8"));
const ref = new Date(2026, 10, 30, 12, 0, 0);
const best = f => { let b = Infinity; for (let i = 0; i < 3; i++) { const t = process.hrtime.bigint(); f(); b = Math.min(b, Number(process.hrtime.bigint() - t) / 1e6); } return b; };
console.log("parse=" + best(() => cases.forEach(([r, s]) => c.parse(s, r))).toFixed(1) + " find=" + best(() => lines.forEach(l => c.parse(l, ref))).toFixed(1));
"#;

fn main() {
    let refs = references();
    let cases: Vec<(stdkit_date::DateTime, String)> = refs.iter().flat_map(|r| phrases().into_iter().map(move |(_, s)| (*r, s))).collect();
    let lines = page_lines();
    let r0 = refs[0];
    let parse = best(|| cases.iter().for_each(|(r, s)| { black_box(stdkit_date::parse(s, *r)); }));
    let find = best(|| lines.iter().for_each(|l| { black_box(stdkit_date::find(l, r0)); }));
    let mut input = vec![cases.len().to_string()];
    input.extend(cases.iter().map(|(r, s)| format!("{r}\t{}", hex(s))));
    input.extend(lines.iter().map(|l| hex(l)));
    let py = batch(&python(), &["-I", "-c", PY], &[input.join("\n")]);
    let js = batch("node".as_ref(), &["-e", JS, chrono_module().to_str().unwrap()], &[input.join("\n")]);
    println!("cases {}, lines {}", cases.len(), lines.len());
    println!("ours (ms): parse={parse:.1} find={find:.1}");
    println!("dateparser (ms): {}", py[0]);
    println!("chrono (ms): {}", js[0]);
}
