//! Corpus and tool runners shared by the comparison test and the benchmark.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

pub fn skip() -> bool {
    std::env::var_os("STDKIT_SKIP_FUZZY_TOOLS").is_some()
}

pub fn python() -> PathBuf {
    root().join(".refs/json-repair-venv/bin/python")
}

pub fn node_modules() -> PathBuf {
    root().join(".refs/npm-fuzzy/node_modules")
}

/// Text lines of Readability's 130 `expected.html` pages (tags removed, a few entities decoded).
pub fn page_lines() -> Vec<String> {
    let dir = root().join(".refs/readability/test/test-pages");
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    pages.sort();
    let mut out = Vec::new();
    for p in pages {
        let html = std::fs::read_to_string(p.join("expected.html")).unwrap();
        let mut text = String::new();
        let mut in_tag = false;
        for c in html.chars() {
            match c {
                '<' => in_tag = true,
                '>' => {
                    in_tag = false;
                    text.push(' ');
                }
                _ if !in_tag => text.push(c),
                _ => {}
            }
        }
        let text = text.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", "\u{a0}");
        for l in text.lines() {
            let l = l.split_whitespace().collect::<Vec<_>>().join(" ");
            if l.chars().count() >= 3 {
                out.push(l);
            }
        }
    }
    out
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
}

/// Typos: delete, insert, replace or swap characters.
pub fn typo(s: &str, rng: &mut Rng) -> String {
    let mut c: Vec<char> = s.chars().collect();
    for _ in 0..1 + rng.below(3) {
        if c.is_empty() {
            break;
        }
        let i = rng.below(c.len());
        match rng.below(4) {
            0 => {
                c.remove(i);
            }
            1 => c.insert(i, ['e', 'a', ' ', 'x', 'é'][rng.below(5)]),
            2 => c[i] = ['o', 'i', 'Z', '-', '1'][rng.below(5)],
            _ if i + 1 < c.len() => c.swap(i, i + 1),
            _ => {}
        }
    }
    c.into_iter().collect()
}

/// Words shuffled, some dropped or duplicated, maybe a typo, maybe case changed.
pub fn reword(s: &str, rng: &mut Rng) -> String {
    let mut w: Vec<&str> = s.split(' ').collect();
    for _ in 0..1 + rng.below(3) {
        let n = w.len();
        match rng.below(3) {
            0 if n > 1 => w.swap(rng.below(n), rng.below(n)),
            1 if n > 1 => {
                w.remove(rng.below(n));
            }
            _ => {
                let x = w[rng.below(n)];
                w.insert(rng.below(n + 1), x);
            }
        }
    }
    let mut out = w.join(" ");
    if rng.below(2) == 0 {
        out = typo(&out, rng);
    }
    if rng.below(4) == 0 {
        out = out.to_uppercase();
    }
    out
}

/// 3009 pairs: 3000 seeded from real page text: word typos, random word pairs, reworded lines,
/// and a phrase against the line it came from (for the partial ratios).
pub fn pairs() -> Vec<(String, String)> {
    let lines = page_lines();
    let mut words: Vec<String> = lines.iter().flat_map(|l| l.split(' ').map(str::to_string)).filter(|w| w.chars().any(char::is_alphanumeric)).collect();
    words.sort();
    words.dedup();
    let mut rng = Rng::new(42);
    let mut out = Vec::new();
    for _ in 0..1500 {
        let w = &words[rng.below(words.len())];
        out.push((w.clone(), typo(w, &mut rng)));
    }
    for _ in 0..500 {
        out.push((words[rng.below(words.len())].clone(), words[rng.below(words.len())].clone()));
    }
    for _ in 0..700 {
        let l: String = lines[rng.below(lines.len())].chars().take(200).collect();
        out.push((l.clone(), reword(&l, &mut rng)));
    }
    for _ in 0..300 {
        let l: String = lines[rng.below(lines.len())].chars().take(300).collect();
        let w: Vec<&str> = l.split(' ').collect();
        let a = rng.below(w.len());
        let b = (a + 1 + rng.below(4)).min(w.len());
        out.push((typo(&w[a..b].join(" "), &mut rng), l.clone()));
    }
    for (a, b) in [("", ""), ("", "a"), ("a", ""), (" ", " "), ("  ", "a b"), ("a\u{a0}b", "b a"), ("_", "_"), ("ab", "ba"), ("a", "a")] {
        out.push((a.to_string(), b.to_string()));
    }
    out
}

/// Seeded queries: word typos, short phrases, phrases over 32 chars, unrelated words.
pub fn fuse_queries(lines: &[String], rng: &mut Rng) -> Vec<String> {
    let mut q = Vec::new();
    for k in 0..300 {
        let l = &lines[rng.below(lines.len())];
        let w: Vec<&str> = l.split(' ').collect();
        let s = match k % 4 {
            0 => typo(w[rng.below(w.len())], rng),
            1 => {
                let a = rng.below(w.len());
                typo(&w[a..(a + 2 + rng.below(3)).min(w.len())].join(" "), rng)
            }
            2 => {
                let c: Vec<char> = l.chars().collect();
                let a = rng.below(c.len().saturating_sub(40).max(1));
                c[a..(a + 35 + rng.below(25)).min(c.len())].iter().collect()
            }
            _ => ["zebra", "quantum", "kimchi", "x", "the"][rng.below(5)].to_string(),
        };
        // fuse.js answers a blank query with every item, unscored; ours returns none
        if !s.trim().is_empty() {
            q.push(s);
        }
    }
    q
}

pub fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

/// Runs a script that reads one case per stdin line and writes one line per case.
pub fn batch(program: &Path, args: &[&str], input: &[String]) -> Vec<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let mut stdin = child.stdin.take().unwrap();
    let text: String = input.iter().map(|l| format!("{l}\n")).collect();
    let writer = std::thread::spawn(move || stdin.write_all(text.as_bytes()).unwrap());
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    let rows: Vec<String> = String::from_utf8(out.stdout).unwrap().lines().map(str::to_string).collect();
    assert_eq!(rows.len(), input.len(), "{program:?} answered {} of {} cases", rows.len(), input.len());
    rows
}
