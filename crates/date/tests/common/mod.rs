//! Seeded phrases by category, reference times, and tool runners.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use stdkit_date::DateTime;

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

pub fn python() -> PathBuf {
    root().join(".refs/json-repair-venv/bin/python")
}

pub fn chrono_module() -> PathBuf {
    root().join(".refs/npm-date/node_modules/chrono-node")
}

pub fn skip() -> bool {
    std::env::var_os("STDKIT_SKIP_DATE_TOOLS").is_some()
}

/// Reference times: Monday noon, leap day morning (Thursday), New Year just after midnight
/// (Wednesday), Monday late evening at a month end, Sunday morning.
pub fn references() -> Vec<DateTime> {
    [(2026, 11, 30, 12, 0, 0), (2024, 2, 29, 9, 41, 17), (2025, 1, 1, 0, 5, 0), (2026, 8, 31, 23, 30, 0), (2026, 11, 29, 9, 0, 0)]
        .iter()
        .map(|&(y, m, d, h, mi, s)| DateTime::new(y, m, d, h, mi, s).unwrap())
        .collect()
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
    pub fn pick<'a>(&mut self, v: &[&'a str]) -> &'a str {
        v[self.below(v.len())]
    }
    pub fn int(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.below(hi - lo + 1)
    }
}

const W: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
const M: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const U: [&str; 6] = ["minute", "hour", "day", "week", "month", "year"];
const N: [&str; 10] = ["1", "2", "3", "5", "10", "a", "an", "one", "two", "three"];
const T: [&str; 15] = ["5pm", "5 pm", "5:30pm", "5:30 pm", "17:30", "9am", "9:15 am", "noon", "midnight", "10:00", "23:59", "12am", "12pm", "7 a.m.", "6:45 p.m."];

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn num_unit(r: &mut Rng) -> String {
    let mut n = r.pick(&N).to_string();
    let u = r.pick(&U);
    if n == "a" || n == "an" {
        n = if u == "hour" { "an" } else { "a" }.to_string();
    }
    let plural = if ["1", "a", "an", "one"].contains(&n.as_str()) { "" } else { "s" };
    format!("{n} {u}{plural}")
}

fn month_name(r: &mut Rng) -> String {
    let m = r.pick(&M);
    let m = if r.below(2) == 0 { &m[..3] } else { m };
    cap(m)
}

/// (category, phrase), 60 distinct tries per category.
pub fn phrases() -> Vec<(&'static str, String)> {
    let mut r = Rng::new(1);
    type Gen = Box<dyn Fn(&mut Rng) -> String>;
    let gens: Vec<(&'static str, Gen)> = vec![
        ("rel_day", Box::new(|r| r.pick(&["today", "tomorrow", "yesterday", "now", "the day after tomorrow", "the day before yesterday"]).to_string())),
        ("ago", Box::new(|r| format!("{} ago", num_unit(r)))),
        ("in", Box::new(|r| format!("in {}", num_unit(r)))),
        ("later", Box::new(|r| format!("{} {}", num_unit(r), r.pick(&["later", "from now"])))),
        ("next_last_unit", Box::new(|r| format!("{} {}", r.pick(&["next", "last", "this"]), r.pick(&["week", "month", "year"])))),
        ("weekday", Box::new(|r| if r.below(2) == 0 { cap(r.pick(&W)) } else { r.pick(&W).to_string() })),
        ("next_last_weekday", Box::new(|r| format!("{} {}", r.pick(&["next", "last", "this"]), r.pick(&W)))),
        ("month_day", Box::new(|r| format!("{} {}{}", month_name(r), r.int(1, 28), r.pick(&["", "st", "th"])))),
        ("month_day_year", Box::new(|r| format!("{} {}, {}", cap(r.pick(&M)), r.int(1, 28), r.int(1990, 2030)))),
        ("day_month_year", Box::new(|r| format!("{} {} {}", r.int(1, 28), cap(&r.pick(&M)[..3]), r.int(1990, 2030)))),
        ("day_of_month", Box::new(|r| format!("{}{} of {}", r.int(1, 28), r.pick(&["st", "th", "nd"]), cap(r.pick(&M))))),
        ("iso", Box::new(|r| format!("{:04}-{:02}-{:02}", r.int(1990, 2030), r.int(1, 12), r.int(1, 28)))),
        ("iso_time", Box::new(|r| format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", r.int(1990, 2030), r.int(1, 12), r.int(1, 28), r.int(0, 23), r.int(0, 59), r.int(0, 59)))),
        ("us_slash", Box::new(|r| format!("{}/{}/{}", r.int(1, 12), r.int(1, 28), r.int(1990, 2030)))),
        ("time", Box::new(|r| r.pick(&T).to_string())),
        ("at_time", Box::new(|r| format!("at {}", r.pick(&T)))),
        ("rel_day_time", Box::new(|r| format!("{} at {}", r.pick(&["today", "tomorrow", "yesterday"]), r.pick(&T)))),
        ("time_rel_day", Box::new(|r| format!("{} {}", r.pick(&T), r.pick(&["today", "tomorrow", "yesterday"])))),
        ("weekday_time", Box::new(|r| format!("{} {} at {}", r.pick(&["next", "last", "this"]), r.pick(&W), r.pick(&T)))),
        ("date_time", Box::new(|r| format!("{} {}, {} at {}", cap(r.pick(&M)), r.int(1, 28), r.int(1990, 2030), r.pick(&T)))),
        ("weekday_date", Box::new(|r| format!("{}, {} {}, {}", cap(r.pick(&W)), cap(r.pick(&M)), r.int(1, 28), r.int(1990, 2030)))),
        ("ago_time", Box::new(|r| format!("{} days ago at {}", r.int(2, 9), r.pick(&T)))),
        ("month_year", Box::new(|r| format!("{} {}", cap(r.pick(&M)), r.int(1990, 2030)))),
    ];
    let mut out = Vec::new();
    for (cat, g) in &gens {
        let mut seen = Vec::new();
        for _ in 0..60 {
            let s = g(&mut r);
            if !seen.contains(&s) {
                seen.push(s.clone());
                out.push((*cat, s));
            }
        }
    }
    out
}

/// Text lines of Readability's test pages (tags removed).
pub fn page_lines() -> Vec<String> {
    let dir = root().join(".refs/readability/test/test-pages");
    let mut pages: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    pages.sort();
    let mut out = Vec::new();
    for p in pages {
        let html = std::fs::read_to_string(p.join("expected.html")).unwrap();
        let (mut text, mut tag) = (String::new(), false);
        for c in html.chars() {
            match c {
                '<' => tag = true,
                '>' => {
                    tag = false;
                    text.push(' ');
                }
                _ if !tag => text.push(c),
                _ => {}
            }
        }
        out.extend(text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| l.len() > 3));
    }
    out
}

pub fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

/// Runs a script reading one case per stdin line and printing one line per case (TZ=UTC).
pub fn batch(program: &Path, args: &[&str], input: &[String]) -> Vec<String> {
    let mut child = Command::new(program)
        .args(args)
        .env("TZ", "UTC")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let mut w = child.stdin.take().unwrap();
    let text: String = input.iter().map(|l| format!("{l}\n")).collect();
    let t = std::thread::spawn(move || w.write_all(text.as_bytes()).unwrap());
    let out = child.wait_with_output().unwrap();
    t.join().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    let rows: Vec<String> = String::from_utf8(out.stdout).unwrap().lines().map(str::to_string).collect();
    assert_eq!(rows.len(), input.len(), "{program:?} answered {} of {}", rows.len(), input.len());
    rows
}

pub const PY_SEARCH: &str = r#"
import sys, datetime, json
from dateparser.search import search_dates
ref = datetime.datetime(2026, 11, 30, 12, 0, 0)
for l in sys.stdin.read().split("\n"):
    if not l: continue
    s = bytes.fromhex(l).decode()
    r = search_dates(s, settings={"RELATIVE_BASE": ref}, languages=["en"]) or []
    print(json.dumps([[t, d.strftime("%Y-%m-%d %H:%M:%S")] for t, d in r]).encode().hex())
"#;

pub const JS_SEARCH: &str = r#"
const c = require(process.argv[1]); const fs = require("fs");
const p = n => String(n).padStart(2, "0");
const f = d => `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
const ref = new Date(2026, 10, 30, 12, 0, 0);
const out = fs.readFileSync(0, "utf8").split("\n").slice(0, -1).map(h => {
  const s = Buffer.from(h, "hex").toString("utf8");
  return Buffer.from(JSON.stringify(c.parse(s, ref).map(r => [r.text, f(r.start.date())])), "utf8").toString("hex");
});
process.stdout.write(out.join("\n") + "\n");
"#;

pub const PY_PARSE: &str = r#"
import sys, datetime, dateparser
for l in sys.stdin.read().split("\n"):
    if not l: continue
    ref, s = l.split("\t"); s = bytes.fromhex(s).decode()
    r = datetime.datetime.strptime(ref, "%Y-%m-%d %H:%M:%S")
    d = dateparser.parse(s, settings={"RELATIVE_BASE": r}, languages=["en"])
    print(d.strftime("%Y-%m-%d %H:%M:%S") if d else "-")
"#;

pub const JS_PARSE: &str = r#"
const c = require(process.argv[1]); const fs = require("fs");
const p = n => String(n).padStart(2, "0");
const f = d => `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
const out = [];
for (const l of fs.readFileSync(0, "utf8").split("\n").slice(0, -1)) {
  const [ref, h] = l.split("\t"); const s = Buffer.from(h, "hex").toString("utf8");
  const [Y, M, D, H, Mi, S] = ref.split(/[- :]/).map(Number);
  const r = c.parse(s, new Date(Y, M - 1, D, H, Mi, S));
  out.push(r.length && r[0].index === 0 && r[0].text.length === s.length ? f(r[0].start.date()) : "-");
}
process.stdout.write(out.join("\n") + "\n");
"#;
