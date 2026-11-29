//! Shared by the comparison tests: the corpus, diff perturbations and reference-tool runners.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

pub fn skip() -> bool {
    std::env::var_os("STDKIT_SKIP_DIFF_TOOLS").is_some()
}

pub struct Pair {
    pub name: String,
    pub old: String,
    pub new: String,
}

fn git_bytes(args: &[&str]) -> Vec<u8> {
    let out = Command::new("git").arg("-C").arg(root()).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?} failed");
    out.stdout
}

fn git(args: &[&str]) -> String {
    String::from_utf8(git_bytes(args)).unwrap()
}

/// Every text file modified by a commit of this repository: (content before, content after).
pub fn history() -> Vec<Pair> {
    let mut out = Vec::new();
    for c in git(&["log", "--format=%H"]).lines() {
        let parent = format!("{c}^");
        if Command::new("git").arg("-C").arg(root()).args(["rev-parse", "-q", "--verify", &parent]).output().unwrap().stdout.is_empty() {
            continue;
        }
        for path in git(&["diff", "--name-only", "--diff-filter=M", &parent, c]).lines() {
            // text files only (a binary file has no line diff to compare)
            let (Ok(old), Ok(new)) = (String::from_utf8(git_bytes(&["show", &format!("{parent}:{path}")])), String::from_utf8(git_bytes(&["show", &format!("{c}:{path}")]))) else { continue };
            out.push(Pair { name: format!("{}:{path}", &c[..7]), old, new });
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

/// Seeded edits (replace, delete, insert copies of other lines) to a real file.
pub fn edited(text: &str, seed: u64) -> String {
    let mut rng = Rng::new(seed);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for _ in 0..1 + rng.below(5) {
        let n = lines.len();
        if n < 4 {
            break;
        }
        let p = rng.below(n);
        let k = 1 + rng.below(3);
        match rng.below(3) {
            0 => {
                for l in lines.iter_mut().skip(p).take(k) {
                    l.push_str(" edited");
                }
            }
            1 => {
                lines.drain(p..(p + k).min(n));
            }
            _ => {
                let src = rng.below(n - k.min(n - 1));
                let copy: Vec<String> = lines[src..(src + k).min(n)].to_vec();
                lines.splice(p..p, copy);
            }
        }
    }
    let mut s = lines.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// Readability's test pages (`expected.html`, all 130) with seeded edits.
pub fn synthetic() -> Vec<Pair> {
    let dir = root().join(".refs/readability/test/test-pages");
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    pages.sort();
    pages
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let old = std::fs::read_to_string(p.join("expected.html")).unwrap();
            let new = edited(&old, i as u64 + 1);
            Pair { name: p.file_name().unwrap().to_string_lossy().into_owned(), old, new }
        })
        .filter(|p| p.old != p.new)
        .collect()
}

pub struct Tmp(pub PathBuf);

impl Tmp {
    pub fn new(tag: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("stdkit-diff-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::create_dir_all(d.join("b")).unwrap();
        Tmp(d)
    }
    pub fn write(&self, name: &str, s: &str) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, s).unwrap();
        p
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `git diff --no-index` from `old` to `new` with headers `a/f` / `b/f`.
pub fn git_diff(t: &Tmp, old: &str, new: &str, minimal: bool) -> String {
    t.write("a/f", old);
    t.write("b/f", new);
    let mut c = Command::new("git");
    c.current_dir(&t.0).args(["diff", "--no-index", "--no-color", "--no-prefix", "--no-ext-diff"]);
    if minimal {
        c.arg("--minimal");
    }
    let out = c.args(["a/f", "b/f"]).output().unwrap();
    String::from_utf8(out.stdout).unwrap()
}

/// `-` and `+` lines in hunk bodies.
pub fn edit_count(d: &str) -> usize {
    d.lines().filter(|l| (l.starts_with('-') && !l.starts_with("--- ")) || (l.starts_with('+') && !l.starts_with("+++ "))).count()
}

/// Apple `patch` (fuzz 2 by default); `None` when it reports failure.
pub fn run_patch(t: &Tmp, old: &str, d: &str) -> Option<String> {
    let f = t.write("pf", old);
    let p = t.write("pp", d);
    let out = t.0.join("pout");
    let _ = std::fs::remove_file(&out);
    let st = Command::new("patch")
        .current_dir(&t.0)
        .args(["-f", "-s", "-N", "-o"])
        .arg(&out)
        .args(["-r", "prej"])
        .arg(&f)
        .arg(&p)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    if st.success() { std::fs::read_to_string(&out).ok() } else { None }
}

/// `git apply` (strict) or `git apply --recount --ignore-whitespace -C1` (lenient) on `a/f`.
pub fn run_git_apply(t: &Tmp, old: &str, d: &str, lenient: bool) -> Option<String> {
    t.write("f", old);
    let p = t.write("gp", d);
    let mut c = Command::new("git");
    c.current_dir(&t.0).args(["apply", "-p1"]);
    if lenient {
        c.args(["--recount", "--ignore-whitespace", "-C1"]);
    }
    let st = c.arg(&p).env("GIT_CEILING_DIRECTORIES", t.0.parent().unwrap()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap();
    if st.success() { std::fs::read_to_string(t.0.join("f")).ok() } else { None }
}

/// Ways a model gets a diff wrong. The intended result is the same new text in every case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    None,
    /// Hunk start lines off by -10..=10.
    LineNumbers,
    /// `@@ @@` with no numbers.
    NoNumbers,
    /// Hunk counts off by +2 / -1.
    Counts,
    /// Context lines re-indented (or given trailing spaces); counts kept right.
    Whitespace,
    /// One context line between changes left out of each hunk that has one (not next to an
    /// inserted line, which would change what the diff means); counts kept right.
    MissingContext,
}

pub const FAULTS: [Fault; 6] = [Fault::None, Fault::LineNumbers, Fault::NoNumbers, Fault::Counts, Fault::Whitespace, Fault::MissingContext];

fn header_nums(h: &str) -> Option<(usize, usize, usize, usize, String)> {
    let rest = h.strip_prefix("@@ -")?;
    let (ranges, tail) = rest.split_once(" @@")?;
    let (o, n) = ranges.split_once(" +")?;
    let r = |s: &str| -> Option<(usize, usize)> {
        match s.split_once(',') {
            Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
            None => Some((s.parse().ok()?, 1)),
        }
    };
    let ((a, b), (c, d)) = (r(o)?, r(n)?);
    Some((a, b, c, d, tail.to_string()))
}

/// `d` (one well-formed file diff) with `fault` applied to every hunk.
pub fn perturb(d: &str, fault: Fault) -> String {
    if fault == Fault::None {
        return d.to_string();
    }
    let lines: Vec<&str> = d.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    let mut hunk_no = 0;
    while i < lines.len() {
        let Some((os, oc, ns, nc, tail)) = header_nums(lines[i]) else {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while j < lines.len() && !lines[j].starts_with("@@") && !lines[j].starts_with("diff ") {
            j += 1;
        }
        let mut body: Vec<String> = lines[i + 1..j].iter().map(|s| s.to_string()).collect();
        let shift = (hunk_no * 13 % 21) as isize - 10;
        hunk_no += 1;
        let moved = |s: usize| if s == 0 { 0 } else { (s as isize + shift).max(1) as usize };
        let header = match fault {
            Fault::LineNumbers => format!("@@ -{},{oc} +{},{nc} @@{tail}", moved(os), moved(ns)),
            Fault::NoNumbers => "@@ @@".to_string(),
            Fault::Counts => {
                let (o2, n2) = if hunk_no % 2 == 1 { (oc + 2, nc + 2) } else { (oc.saturating_sub(1), nc.saturating_sub(1)) };
                format!("@@ -{os},{o2} +{ns},{n2} @@{tail}")
            }
            Fault::Whitespace => {
                for l in body.iter_mut().filter(|l| l.starts_with(' ')) {
                    let text = &l[1..];
                    let indent = text.len() - text.trim_start().len();
                    *l = if indent > 0 { format!(" {}{}", &text[..indent / 2], text.trim_start()) } else { format!("{l}  ") };
                }
                format!("@@ -{os},{oc} +{ns},{nc} @@{tail}")
            }
            Fault::MissingContext => {
                // A context line between two lines that are not inserted lines: leaving it out
                // keeps the diff's meaning (next to an inserted line it would move the insert).
                let not_insert = |k: usize| !body[k].starts_with('+');
                let is_change = |l: &String| l.starts_with('-') || l.starts_with('+');
                let pick = (1..body.len().saturating_sub(1)).find(|&k| {
                    body[k].starts_with(' ') && not_insert(k - 1) && not_insert(k + 1) && body[..k].iter().any(is_change) && body[k + 1..].iter().any(is_change)
                });
                let (mut oc, mut nc, mut os, mut ns) = (oc, nc, os, ns);
                if let Some(k) = pick {
                    body.remove(k);
                    oc -= 1;
                    nc -= 1;
                    if k == 0 {
                        os += 1;
                        ns += 1;
                    }
                }
                format!("@@ -{os},{oc} +{ns},{nc} @@{tail}")
            }
            Fault::None => unreachable!(),
        };
        out.push(header);
        out.extend(body);
        i = j;
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

pub fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(s: &str) -> String {
    let bytes: Vec<u8> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect();
    String::from_utf8(bytes).unwrap()
}

/// Runs a script that reads cases (one line each on stdin) and writes one line per case.
pub fn batch(program: &Path, args: &[&str], input: &[String]) -> Vec<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let text: String = input.iter().map(|l| format!("{l}\n")).collect();
    child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    let s = String::from_utf8(out.stdout).unwrap();
    let rows: Vec<String> = s.lines().map(str::to_string).collect();
    assert_eq!(rows.len(), input.len(), "{program:?} answered {} of {} cases", rows.len(), input.len());
    rows
}

pub fn node_modules() -> PathBuf {
    root().join(".refs/npm-diff/node_modules")
}

pub fn python() -> PathBuf {
    root().join(".refs/json-repair-venv/bin/python")
}
