//! Compares with Apple `patch` 2.0, `git diff` / `git apply` 2.54, npm `diff` 9.0.0 (jsdiff),
//! Python `difflib` and `unidiff` 1.0.1, run live (npm and Python packages from
//! `<workspace>/.refs`).
//!
//! Corpus: every file modified by a commit of this repository, plus Readability's 130 test
//! pages (`expected.html`) with seeded edits.
//!
//! * Our diffs: `patch`, `git apply` and our `apply` turn old into new on every pair, and
//!   the number of `-`/`+` lines equals `git diff --minimal`'s.
//! * Applying `git diff` output with model-style faults: our result is never a wrong text;
//!   every case all tools apply correctly, we apply correctly; our correct count per fault
//!   stays at or above [`MIN_OURS_OK`].
//! * Parsing: same files, hunks and lines as `unidiff`.
//!
//! Set `STDKIT_SKIP_DIFF_TOOLS=1` to skip; otherwise missing tools fail the test.
//! `STDKIT_DIFF_DUMP=<dir>` writes each failing case (old, new, diff, ours) there;
//! with `STDKIT_DIFF_DUMP_ALL=1` also every case ours refused.

mod common;

use common::*;
use stdkit_diff::{apply, parse, unified_diff, DiffOptions, LineKind};

/// Fault → minimum cases our apply gets right (measured, see the README table).
const MIN_OURS_OK: [(Fault, usize); 6] = [
    (Fault::None, 183),
    (Fault::LineNumbers, 182),
    (Fault::NoNumbers, 180),
    (Fault::Counts, 183),
    (Fault::Whitespace, 183),
    (Fault::MissingContext, 183),
];

fn corpus() -> Vec<Pair> {
    let mut v = history();
    v.extend(synthetic());
    v
}

const JS_COUNT: &str = r#"
const Diff = require(process.argv[1] + "/diff");
const fs = require("fs");
const un = s => Buffer.from(s, "hex").toString("utf8");
for (const l of fs.readFileSync(0, "utf8").split("\n").filter(x => x)) {
  const [a, b] = l.split("\t").map(un);
  const p = Diff.createTwoFilesPatch("a/f", "b/f", a, b, "", "", { context: 3 });
  process.stdout.write(p.split("\n").filter(x => /^[-+]/.test(x) && !/^(---|\+\+\+) /.test(x)).length + "\n");
}
"#;

const PY_COUNT: &str = r#"
import sys, difflib
for l in sys.stdin.read().split("\n"):
    if not l: continue
    a, b = (bytes.fromhex(x).decode() for x in l.split("\t"))
    d = difflib.unified_diff(a.splitlines(True), b.splitlines(True), "a/f", "b/f", n=3)
    print(sum(1 for x in d if x[:1] in "-+" and not x.startswith(("--- ", "+++ "))))
"#;

#[test]
fn our_diffs_apply_everywhere_and_are_minimal() {
    if skip() {
        return;
    }
    let pairs = corpus();
    let t = Tmp::new("out");
    let opts = DiffOptions { old_name: "a/f", new_name: "b/f", ..Default::default() };
    let (mut ours_total, mut minimal_total, mut git_total, mut bad) = (0, 0, 0, Vec::new());
    let mut cases = Vec::new();
    for p in &pairs {
        let d = unified_diff(&p.old, &p.new, &opts);
        let n = edit_count(&d);
        let minimal = edit_count(&git_diff(&t, &p.old, &p.new, true));
        ours_total += n;
        minimal_total += minimal;
        git_total += edit_count(&git_diff(&t, &p.old, &p.new, false));
        cases.push(format!("{}\t{}", hex(&p.old), hex(&p.new)));
        let checks = [
            ("ours", apply(&p.old, &d).ok()),
            ("patch", run_patch(&t, &p.old, &d)),
            ("git apply", run_git_apply(&t, &p.old, &d, false)),
        ];
        for (tool, got) in checks {
            if got.as_deref() != Some(p.new.as_str()) {
                bad.push(format!("{}: {tool} did not reproduce new", p.name));
            }
        }
        if n != minimal {
            bad.push(format!("{}: {n} edit lines, git --minimal {minimal}", p.name));
        }
    }
    let js: usize = batch("node".as_ref(), &["-e", JS_COUNT, node_modules().to_str().unwrap()], &cases).iter().map(|s| s.parse::<usize>().unwrap()).sum();
    let py: usize = batch(&python(), &["-I", "-c", PY_COUNT], &cases).iter().map(|s| s.parse::<usize>().unwrap()).sum();
    eprintln!(
        "pairs {}; edit lines: ours {ours_total}, git --minimal {minimal_total}, git {git_total}, jsdiff {js}, difflib {py}",
        pairs.len()
    );
    for b in &bad {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty());
}

const JS_APPLY: &str = r#"
const Diff = require(process.argv[1] + "/diff");
const fs = require("fs");
const un = s => Buffer.from(s, "hex").toString("utf8");
const hx = s => s === false ? "!" : Buffer.from(s, "utf8").toString("hex");
for (const l of fs.readFileSync(0, "utf8").split("\n").filter(x => x)) {
  const [a, p] = l.split("\t").map(un);
  const run = f => { try { return hx(Diff.applyPatch(a, p, { fuzzFactor: f })); } catch (e) { return "!"; } };
  process.stdout.write(run(0) + "\t" + run(2) + "\n");
}
"#;

const TOOLS: [&str; 6] = ["patch", "git apply", "git apply lenient", "jsdiff", "jsdiff fuzz 2", "ours"];

#[test]
fn faulty_diffs_apply_right_or_not_at_all() {
    if skip() {
        return;
    }
    let pairs = corpus();
    let t = Tmp::new("apply");
    // (fault, pair index, diff)
    let mut cases: Vec<(Fault, usize, String)> = Vec::new();
    for (k, p) in pairs.iter().enumerate() {
        let base = git_diff(&t, &p.old, &p.new, false);
        for f in FAULTS {
            cases.push((f, k, perturb(&base, f)));
        }
    }
    let js_in: Vec<String> = cases.iter().map(|(_, k, d)| format!("{}\t{}", hex(&pairs[*k].old), hex(d))).collect();
    let js = batch("node".as_ref(), &["-e", JS_APPLY, node_modules().to_str().unwrap()], &js_in);
    // [fault][tool] = (ok, wrong, failed)
    let mut table = [[(0usize, 0usize, 0usize); 6]; 6];
    let mut bad = Vec::new();
    for ((fault, k, d), js_row) in cases.iter().zip(&js) {
        let p = &pairs[*k];
        let (j0, j2) = js_row.split_once('\t').unwrap();
        let un = |s: &str| (s != "!").then(|| unhex(s));
        let got = [
            run_patch(&t, &p.old, d),
            run_git_apply(&t, &p.old, d, false),
            run_git_apply(&t, &p.old, d, true),
            un(j0),
            un(j2),
            apply(&p.old, d).ok(),
        ];
        let fi = FAULTS.iter().position(|f| f == fault).unwrap();
        for (ti, g) in got.iter().enumerate() {
            let cell = &mut table[fi][ti];
            match g {
                Some(s) if *s == p.new => cell.0 += 1,
                Some(_) => cell.1 += 1,
                None => cell.2 += 1,
            }
        }
        let ours_ok = got[5].as_deref() == Some(p.new.as_str());
        let all_right = got[..5].iter().all(|g| g.as_deref() == Some(p.new.as_str()));
        if let Some(dir) = std::env::var_os("STDKIT_DIFF_DUMP").filter(|_| !ours_ok && (got[5].is_some() || all_right || std::env::var_os("STDKIT_DIFF_DUMP_ALL").is_some())) {
            let base = std::path::Path::new(&dir).join(format!("{}-{fault:?}", p.name.replace(['/', ':'], "_")));
            std::fs::create_dir_all(&base).unwrap();
            for (n, s) in [("old", &p.old), ("new", &p.new), ("diff", d), ("ours", got[5].as_ref().unwrap_or(&String::new()))] {
                std::fs::write(base.join(n), s).unwrap();
            }
        }
        if got[5].is_some() && !ours_ok {
            bad.push(format!("{} {fault:?}: ours applied to a wrong text", p.name));
        }
        if all_right && !ours_ok {
            bad.push(format!("{} {fault:?}: all tools right, ours not", p.name));
        }
    }
    eprintln!("pairs {}; per fault, right / wrong text / refused:", pairs.len());
    eprintln!("{:<15} {}", "fault", TOOLS.map(|t| format!("{t:>20}")).join(""));
    for (fi, f) in FAULTS.iter().enumerate() {
        let cells: String = table[fi].iter().map(|c| format!("{:>20}", format!("{}/{}/{}", c.0, c.1, c.2))).collect();
        eprintln!("{:<15} {cells}", format!("{f:?}"));
        let min = MIN_OURS_OK.iter().find(|m| m.0 == *f).unwrap().1;
        if table[fi][5].0 < min {
            bad.push(format!("{f:?}: ours right on {}, expected at least {min}", table[fi][5].0));
        }
    }
    for b in &bad {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty());
}

const PY_PARSE: &str = r#"
import sys, unidiff
h = lambda s: s.encode().hex()
for l in sys.stdin.read().split("\n"):
    if not l: continue
    out = []
    for f in unidiff.PatchSet(bytes.fromhex(l).decode()):
        out.append("F," + h(f.source_file) + "," + h(f.target_file))
        for k in f:
            out.append("H,%d,%d,%d,%d,%s" % (k.source_start, k.source_length, k.target_start, k.target_length, h(k.section_header)))
            for x in k:
                if x.line_type in "-+ ":
                    out.append("L," + x.line_type + h(x.value.rstrip("\n")))
    print(";".join(out))
"#;

fn ours_shape(d: &str) -> String {
    let h = hex;
    let mut out = Vec::new();
    for f in parse(d).unwrap() {
        let name = |p: &Option<String>| h(p.as_deref().unwrap_or("/dev/null"));
        out.push(format!("F,{},{}", name(&f.old_path), name(&f.new_path)));
        for k in &f.hunks {
            out.push(format!(
                "H,{},{},{},{},{}",
                k.old_start.unwrap(),
                k.old_count(),
                k.new_start.unwrap(),
                k.new_count(),
                h(&k.section)
            ));
            for l in &k.lines {
                let c = match l.kind {
                    LineKind::Context => ' ',
                    LineKind::Delete => '-',
                    LineKind::Insert => '+',
                };
                out.push(format!("L,{c}{}", h(&l.text)));
            }
        }
    }
    out.join(";")
}

#[test]
fn parses_like_unidiff() {
    if skip() {
        return;
    }
    let t = Tmp::new("parse");
    let root = root();
    let git_raw = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(&root).args(args).output().unwrap().stdout;
    let git = |args: &[&str]| String::from_utf8(git_raw(args)).unwrap();
    let mut diffs: Vec<String> = Vec::new();
    for c in git(&["log", "--format=%H", "--skip=0"]).lines().filter(|c| !git(&["rev-parse", "-q", "--verify", &format!("{c}^")]).is_empty()) {
        // a commit whose diff is not UTF-8 (raw bytes of a file git took for text) is skipped
        if let Ok(d) = String::from_utf8(git_raw(&["diff", "--no-color", &format!("{c}^"), c])) {
            diffs.push(d);
        }
    }
    let commits = diffs.len();
    for p in corpus() {
        diffs.push(git_diff(&t, &p.old, &p.new, false));
    }
    let input: Vec<String> = diffs.iter().map(|d| hex(d)).collect();
    let theirs = batch(&python(), &["-I", "-c", PY_PARSE], &input);
    let mut bad = 0;
    for (d, th) in diffs.iter().zip(&theirs) {
        let ours = ours_shape(d);
        if ours != *th {
            bad += 1;
            let (o, t): (Vec<&str>, Vec<&str>) = (ours.split(';').collect(), th.split(';').collect());
            let k = o.iter().zip(&t).position(|(a, b)| a != b).unwrap_or(o.len().min(t.len()));
            let show = |v: &[&str]| v.get(k).map(|x| x.split(',').map(|p| if p.len() > 2 && p.len() % 2 == 0 && p.bytes().all(|b| b.is_ascii_hexdigit()) { unhex(p) } else { p.to_string() }).collect::<Vec<_>>().join(","));
            eprintln!("FAIL differs from unidiff: {} at item {k}: ours {:?}, unidiff {:?}", d.lines().next().unwrap_or(""), show(&o), show(&t));
        }
    }
    eprintln!("diffs {} ({commits} multi-file commits), same structure as unidiff: {}", diffs.len(), diffs.len() - bad);
    assert_eq!(bad, 0);
}
