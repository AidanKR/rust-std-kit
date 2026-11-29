//! Seeded random documents and queries for the differential tests and the benchmark.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

pub fn python() -> PathBuf {
    root().join(".refs/json-repair-venv/bin/python")
}

pub fn node_modules() -> PathBuf {
    root().join(".refs/npm-jsonpath/node_modules")
}

pub fn skip() -> bool {
    std::env::var_os("STDKIT_SKIP_JSONQUERY_TOOLS").is_some()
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
    pub fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
}

pub const KEYS: [&str; 8] = ["a", "b", "c", "name", "id", "tags", "x y", "ü"];
const STRINGS: [&str; 9] = ["\"a\"", "\"b\"", "\"foo\"", "\"Foo\"", "\"ab\"", "\"\"", "\"한글\"", "\"a.c\"", "\"10\""];
const NUMBERS: [&str; 8] = ["0", "1", "2", "-3", "10", "2.5", "-0.5", "100"];

/// A random JSON document (as text) up to `depth` levels deep.
pub fn doc(rng: &mut Rng, depth: usize) -> String {
    let leaf = |rng: &mut Rng| -> String {
        match rng.below(6) {
            0 | 1 => rng.pick(&NUMBERS).to_string(),
            2 | 3 => rng.pick(&STRINGS).to_string(),
            4 => ["true", "false"][rng.below(2)].to_string(),
            _ => "null".to_string(),
        }
    };
    if depth == 0 || rng.below(4) == 0 {
        return leaf(rng);
    }
    let n = rng.below(5);
    if rng.below(2) == 0 {
        let items: Vec<String> = (0..n).map(|_| doc(rng, depth - 1)).collect();
        format!("[{}]", items.join(","))
    } else {
        let mut keys: Vec<&str> = Vec::new();
        for _ in 0..n {
            let k = *rng.pick(&KEYS);
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        let items: Vec<String> = keys.iter().map(|k| format!("\"{k}\":{}", doc(rng, depth - 1))).collect();
        format!("{{{}}}", items.join(","))
    }
}

fn jp_key(rng: &mut Rng) -> String {
    let k = *rng.pick(&KEYS);
    if k.contains(' ') || rng.below(4) == 0 { format!("\"{k}\"") } else { k.to_string() }
}

fn jp_literal(rng: &mut Rng) -> String {
    match rng.below(7) {
        0 => format!("`{}`", rng.pick(&NUMBERS)),
        1 => format!("`{}`", rng.pick(&STRINGS)),
        2 => "'foo'".to_string(),
        3 => "`[1, 2]`".to_string(),
        4 => "`{\"a\": 1}`".to_string(),
        5 => "`true`".to_string(),
        _ => "`null`".to_string(),
    }
}

/// A random JMESPath expression.
pub fn jmes(rng: &mut Rng, depth: usize) -> String {
    if depth == 0 {
        return match rng.below(5) {
            0..=2 => jp_key(rng),
            3 => "@".to_string(),
            _ => jp_literal(rng),
        };
    }
    let e = |rng: &mut Rng| jmes(rng, depth - 1);
    match rng.below(22) {
        0 | 1 => format!("{}.{}", e(rng), jp_key(rng)),
        2 => format!("{}[{}]", e(rng), ["0", "1", "-1", "5"][rng.below(4)]),
        3 => format!("{}[{}]", e(rng), ["::-1", "1:", ":2", "0:3:2", "-2:", "::2"][rng.below(6)]),
        4 => format!("{}[*].{}", e(rng), jp_key(rng)),
        5 => format!("{}.*", e(rng)),
        6 => format!("{}[]", e(rng)),
        7 => format!("{}[?{} {} {}]", e(rng), jp_key(rng), ["==", "!=", "<", ">=", ">"][rng.below(5)], jp_literal(rng)),
        8 => format!("{}[?{}]", e(rng), jp_key(rng)),
        9 => format!("{} | {}", e(rng), e(rng)),
        10 => format!("{} || {}", e(rng), e(rng)),
        11 => format!("{} && {}", e(rng), e(rng)),
        12 => format!("!{}", e(rng)),
        13 => format!("[{}, {}]", e(rng), e(rng)),
        14 => format!("{{k: {}, \"m n\": {}}}", e(rng), e(rng)),
        15 => format!("({})", e(rng)),
        _ => {
            let a = e(rng);
            let f = [
                "length", "keys", "values", "sort", "reverse", "to_array", "to_string", "to_number", "type", "abs", "avg", "sum", "max", "min",
                "ceil", "floor",
            ];
            match rng.below(8) {
                0 => format!("sort_by({a}, &{})", jp_key(rng)),
                1 => format!("{}({a}, &{})", ["max_by", "min_by"][rng.below(2)], jp_key(rng)),
                2 => format!("map(&{}, {a})", jp_key(rng)),
                3 => format!("join(', ', {a})"),
                4 => format!("{}({a}, {})", ["contains", "starts_with", "ends_with"][rng.below(3)], jp_literal(rng)),
                5 => format!("{}({a}, {})", ["not_null", "merge"][rng.below(2)], e(rng)),
                _ => format!("{}({a})", rng.pick(&f)),
            }
        }
    }
}

fn path_name(rng: &mut Rng) -> String {
    let k = *rng.pick(&KEYS);
    if k.chars().all(|c| c.is_alphanumeric()) && rng.below(2) == 0 { format!(".{k}") } else { format!("['{k}']") }
}

fn path_literal(rng: &mut Rng) -> String {
    match rng.below(5) {
        0 | 1 => rng.pick(&NUMBERS).to_string(),
        2 | 3 => rng.pick(&STRINGS).to_string(),
        _ => ["true", "false", "null"][rng.below(3)].to_string(),
    }
}

fn path_filter(rng: &mut Rng, depth: usize) -> String {
    let k = rng.pick(&KEYS[..6]);
    let cmp = ["==", "!=", "<", "<=", ">", ">="][rng.below(6)];
    let base = match rng.below(9) {
        0 => format!("@.{k} {cmp} {}", path_literal(rng)),
        1 => format!("@.{k}"),
        2 => format!("length(@.{k}) {cmp} {}", rng.below(4)),
        3 => format!("count(@.*) {cmp} {}", rng.below(4)),
        4 => format!("match(@.{k}, '{}')", ["[a-z]+", "a.*", "F.o", "\\\\p{Lu}.*"][rng.below(4)]),
        5 => format!("search(@, '{}')", ["a", "^f", "b$", "[0-9]"][rng.below(4)]),
        6 => format!("value(@..{k}) {cmp} {}", path_literal(rng)),
        7 => format!("@ {cmp} {}", path_literal(rng)),
        _ => format!("!@.{k}"),
    };
    if depth > 0 && rng.below(3) == 0 {
        let op = ["&&", "||"][rng.below(2)];
        return format!("({base}) {op} {}", path_filter(rng, depth - 1));
    }
    base
}

/// A random JSONPath query.
pub fn jsonpath(rng: &mut Rng, filters: bool) -> String {
    let mut q = String::from("$");
    for _ in 0..1 + rng.below(4) {
        let seg = match rng.below(if filters { 9 } else { 8 }) {
            0 | 1 => path_name(rng),
            2 => format!("[{}]", ["0", "1", "-1", "3"][rng.below(4)]),
            3 => format!("[{}]", ["1:", ":2", "::-1", "0:4:2", "-2:"][rng.below(5)]),
            4 => "[*]".to_string(),
            5 => format!("..{}", rng.pick(&KEYS[..6])),
            6 => "..[*]".to_string(),
            7 => format!("[{}, {}]", ["0", "'a'", "'b'"][rng.below(3)], ["1", "'name'", "-1"][rng.below(3)]),
            _ => format!("[?{}]", path_filter(rng, 1)),
        };
        q.push_str(&seg);
    }
    q
}

pub fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(s: &str) -> String {
    String::from_utf8((0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()).unwrap()
}

/// Runs a script reading one case per stdin line and printing one line per case.
pub fn batch(program: &Path, args: &[&str], input: &[String]) -> Vec<String> {
    let mut child = Command::new(program)
        .args(args)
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
