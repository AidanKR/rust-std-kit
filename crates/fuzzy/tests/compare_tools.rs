//! Compares with Python `rapidfuzz` 3.14.6 (compiled module) and npm `fuse.js` 7.5.0, run live
//! from `<workspace>/.refs`, on text from Readability's 130 test pages with seeded edits.
//!
//! * 27 values per pair (10 `fuzz` ratios, 7 distances, 8 normalized similarities, Jaro and
//!   Jaro-Winkler) on 3009 pairs: every value bit-for-bit equal.
//! * `process.extract` (WRatio; ratio with `default_process`): same top 5 and scores.
//! * `utils.default_process` on every Unicode scalar value, and the word-splitting whitespace.
//! * fuse.js search with two option sets: same hits in the same order; scores within
//!   [`FUSE_TOLERANCE`] (`Math.pow` and Rust `powf` could differ by an ulp; the bit-equal count
//!   is printed).
//!
//! * OSA and Damerau-Levenshtein on 4000 random pairs (non-ASCII, up to 299 chars): equal.
//!
//! Set `STDKIT_SKIP_FUZZY_TOOLS=1` to skip; otherwise missing tools fail the test.

mod common;

use common::*;
use stdkit_fuzzy as fz;

const FUSE_TOLERANCE: f64 = 1e-12;

const PY_SCORES: &str = r#"
import sys
from rapidfuzz import fuzz as f
from rapidfuzz.distance import Levenshtein as L, Indel as I, LCSseq as C, Hamming as H, OSA as O, DamerauLevenshtein as D, Jaro as J, JaroWinkler as W
for l in sys.stdin.read().split("\n"):
    if not l: continue
    a, b = (bytes.fromhex(x).decode() for x in l.split("\t"))
    v = [f.ratio(a,b), f.partial_ratio(a,b), f.token_sort_ratio(a,b), f.token_set_ratio(a,b), f.token_ratio(a,b),
         f.partial_token_sort_ratio(a,b), f.partial_token_set_ratio(a,b), f.partial_token_ratio(a,b), f.WRatio(a,b), f.QRatio(a,b),
         L.distance(a,b), L.distance(a,b,weights=(1,1,2)), I.distance(a,b), C.similarity(a,b), H.distance(a,b), O.distance(a,b), D.distance(a,b)]
    v += [m.normalized_similarity(a,b) for m in (L, I, C, H, O, D, J, W)] + [J.similarity(a,b), W.similarity(a,b)]
    print(",".join(repr(float(x)) for x in v))
"#;

const NAMES: [&str; 27] = [
    "ratio", "partial_ratio", "token_sort_ratio", "token_set_ratio", "token_ratio", "partial_token_sort_ratio",
    "partial_token_set_ratio", "partial_token_ratio", "WRatio", "QRatio", "Levenshtein", "Levenshtein(1,1,2)", "Indel",
    "LCSseq", "Hamming", "OSA", "DamerauLevenshtein", "norm Levenshtein", "norm Indel", "norm LCSseq", "norm Hamming",
    "norm OSA", "norm DamerauLevenshtein", "norm Jaro", "norm JaroWinkler", "Jaro", "JaroWinkler",
];

fn ours(a: &str, b: &str) -> [f64; 27] {
    use fz::Metric::*;
    let n = |m| fz::normalized_similarity(m, a, b);
    [
        fz::ratio(a, b),
        fz::partial_ratio(a, b),
        fz::token_sort_ratio(a, b),
        fz::token_set_ratio(a, b),
        fz::token_ratio(a, b),
        fz::partial_token_sort_ratio(a, b),
        fz::partial_token_set_ratio(a, b),
        fz::partial_token_ratio(a, b),
        fz::wratio(a, b),
        fz::qratio(a, b),
        fz::levenshtein(a, b) as f64,
        fz::levenshtein_weighted(a, b, (1, 1, 2)) as f64,
        fz::indel(a, b) as f64,
        fz::lcs_seq(a, b) as f64,
        fz::hamming(a, b) as f64,
        fz::osa(a, b) as f64,
        fz::damerau_levenshtein(a, b) as f64,
        n(Levenshtein),
        n(Indel),
        n(LcsSeq),
        n(Hamming),
        n(Osa),
        n(DamerauLevenshtein),
        n(Jaro),
        n(JaroWinkler),
        fz::jaro(a, b),
        fz::jaro_winkler(a, b),
    ]
}

#[test]
fn scores_equal_rapidfuzz() {
    if skip() {
        return;
    }
    let pairs = pairs();
    let input: Vec<String> = pairs.iter().map(|(a, b)| format!("{}\t{}", hex(a), hex(b))).collect();
    let theirs = batch(&python(), &["-I", "-c", PY_SCORES], &input);
    let mut wrong = [0usize; 27];
    let mut shown = 0;
    for ((a, b), row) in pairs.iter().zip(&theirs) {
        let want: Vec<f64> = row.split(',').map(|x| x.parse().unwrap()).collect();
        let got = ours(a, b);
        for k in 0..27 {
            if got[k].to_bits() != want[k].to_bits() {
                wrong[k] += 1;
                if shown < 10 {
                    shown += 1;
                    eprintln!("FAIL {}({a:?}, {b:?}): ours {}, rapidfuzz {}", NAMES[k], got[k], want[k]);
                }
            }
        }
    }
    eprintln!("pairs {}, values {}, unequal {}", pairs.len(), pairs.len() * 27, wrong.iter().sum::<usize>());
    for k in 0..27 {
        if wrong[k] > 0 {
            eprintln!("  {}: {} unequal", NAMES[k], wrong[k]);
        }
    }
    assert_eq!(wrong.iter().sum::<usize>(), 0);
}

const PY_EXTRACT: &str = r#"
import sys
from rapidfuzz import process, fuzz, utils
rows = [bytes.fromhex(x).decode() for x in sys.stdin.read().split("\n") if x]
n = int(rows[0]); choices = rows[1:1 + n]
for q in rows[1 + n:]:
    a = process.extract(q, choices, limit=5)
    b = process.extract(q, choices, scorer=fuzz.ratio, processor=utils.default_process, limit=5)
    c = process.extractOne(q, choices)
    print(" ".join("%d:%r" % (r[2], float(r[1])) for r in a) + "|" + " ".join("%d:%r" % (r[2], float(r[1])) for r in b) + "|%d:%r" % (c[2], float(c[1])))
print("done")
"#;

fn fmt(r: &[fz::Scored]) -> String {
    r.iter().map(|s| format!("{}:{:?}", s.index, s.score)).collect::<Vec<_>>().join(" ")
}

#[test]
fn extract_equals_rapidfuzz() {
    if skip() {
        return;
    }
    let lines = page_lines();
    let mut rng = Rng::new(7);
    let choices: Vec<String> = (0..1000).map(|_| lines[rng.below(lines.len())].chars().take(120).collect()).collect();
    let queries: Vec<String> = (0..200)
        .map(|k| {
            let c = &choices[rng.below(choices.len())];
            if k % 2 == 0 { typo(c, &mut rng) } else { reword(c, &mut rng) }
        })
        .collect();
    let mut input = vec![hex(&choices.len().to_string())];
    input.extend(choices.iter().chain(&queries).map(|s| hex(s)));
    // one answer line per query plus "done"; pad the expected count to the input length
    let rows = batch_rows(&input, queries.len());
    let opts = fz::ExtractOptions { scorer: fz::Scorer::RATIO, processor: Some(fz::default_process), ..Default::default() };
    let mut bad = 0;
    for (q, row) in queries.iter().zip(&rows) {
        let one = fz::extract_one(q, &choices).unwrap();
        let mine = format!("{}|{}|{}:{:?}", fmt(&fz::extract(q, &choices)), fmt(&fz::extract_with(q, &choices, &opts)), one.index, one.score);
        if mine != *row {
            bad += 1;
            eprintln!("FAIL {q:?}\n  ours      {mine}\n  rapidfuzz {row}");
        }
    }
    eprintln!("queries {}, choices {}, same top 5 and best: {}", queries.len(), choices.len(), queries.len() - bad);
    assert_eq!(bad, 0);
}

fn batch_rows(input: &[String], answers: usize) -> Vec<String> {
    let out = run(&python(), &["-I", "-c", PY_EXTRACT], &input.join("\n"));
    let rows: Vec<String> = out.lines().map(str::to_string).collect();
    assert_eq!(rows.len(), answers + 1);
    rows
}

fn run(program: &std::path::Path, args: &[&str], stdin: &str) -> String {
    use std::io::Write as _;
    let mut child = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let mut w = child.stdin.take().unwrap();
    let text = format!("{stdin}\n");
    let t = std::thread::spawn(move || w.write_all(text.as_bytes()).unwrap());
    let out = child.wait_with_output().unwrap();
    t.join().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    String::from_utf8(out.stdout).unwrap()
}

const PY_PROCESS: &str = r#"
import sys
from rapidfuzz import utils, fuzz
cs = [c for c in range(0x110000) if not 0xD800 <= c <= 0xDFFF]
s = "".join("a" + chr(c) for c in cs) + "a"
print(utils.default_process(s).encode("utf-8", "surrogatepass").hex())
print(" ".join("%x" % c for c in cs if fuzz.token_sort_ratio("ab" + chr(c) + "cd", "cd ab") == 100.0))
"#;

#[test]
fn default_process_and_whitespace_equal_rapidfuzz() {
    if skip() {
        return;
    }
    let out = run(&python(), &["-I", "-c", PY_PROCESS], "");
    let mut lines = out.lines();
    let theirs = String::from_utf8((0..lines.next().unwrap().len()).step_by(2).map(|i| u8::from_str_radix(&out[i..i + 2], 16).unwrap()).collect()).unwrap();
    let all: Vec<char> = (0..0x110000u32).filter_map(char::from_u32).collect();
    let mut s = String::new();
    for &c in &all {
        s.push('a');
        s.push(c);
    }
    s.push('a');
    let mine = fz::default_process(&s);
    let (m, t): (Vec<char>, Vec<char>) = (mine.chars().collect(), theirs.chars().collect());
    let differ: Vec<char> = (0..all.len()).filter(|&k| m.get(2 * k + 1) != t.get(2 * k + 1)).map(|k| all[k]).collect();
    eprintln!("default_process: {} chars, {} differ, first {:?}", all.len(), differ.len(), differ.iter().take(10).map(|c| format!("U+{:04X}", *c as u32)).collect::<Vec<_>>());
    let spaces: Vec<u32> = lines.next().unwrap_or("").split(' ').filter(|x| !x.is_empty()).map(|x| u32::from_str_radix(x, 16).unwrap()).collect();
    let ours_spaces: Vec<u32> = all.iter().filter(|&&c| fz::token_sort_ratio(&format!("ab{c}cd"), "cd ab") == 100.0).map(|&c| c as u32).collect();
    eprintln!("word separators: rapidfuzz {}, ours {}", spaces.len(), ours_spaces.len());
    assert_eq!(m.len(), t.len());
    assert!(differ.is_empty());
    assert_eq!(ours_spaces, spaces);
}

const JS_FUSE: &str = r#"
const Fuse = require(process.argv[1] + "/fuse.js");
const fs = require("fs");
const rows = fs.readFileSync(0, "utf8").split("\n").slice(0, -1).map(x => Buffer.from(x, "hex").toString("utf8"));
const n = +rows[0]; const items = rows.slice(1, 1 + n);
const a = new Fuse(items, { includeScore: true });
const b = new Fuse(items, { includeScore: true, ignoreLocation: true, threshold: 0.4 });
const out = rows.slice(1 + n).map(q => [a, b].map(f => f.search(q).map(r => r.refIndex + ":" + r.score).join(" ")).join("|"));
process.stdout.write(out.join("\n") + "\n");
"#;

#[test]
fn fuse_search_equals_fuse_js() {
    if skip() {
        return;
    }
    let lines = page_lines();
    let mut rng = Rng::new(11);
    let items: Vec<String> = (0..2000).map(|_| lines[rng.below(lines.len())].chars().take(300).collect()).collect();
    let queries = fuse_queries(&lines, &mut rng);
    let mut input = vec![hex(&items.len().to_string())];
    input.extend(items.iter().chain(&queries).map(|s| hex(s)));
    let out = run("node".as_ref(), &["-e", JS_FUSE, node_modules().to_str().unwrap()], &input.join("\n"));
    let rows: Vec<&str> = out.lines().collect();
    assert_eq!(rows.len(), queries.len());
    let b = fz::FuseOptions { ignore_location: true, threshold: 0.4, ..Default::default() };
    let (mut same_order, mut exact, mut hits, mut max_diff) = (0, 0, 0, 0.0f64);
    for (q, row) in queries.iter().zip(&rows) {
        let mut ok = true;
        for (opts, theirs) in [fz::FuseOptions::default(), b.clone()].iter().zip(row.split('|')) {
            let mine = fz::fuse_search(&items, q, opts);
            let theirs: Vec<(usize, f64)> =
                theirs.split(' ').filter(|x| !x.is_empty()).map(|x| x.split_once(':').map(|(i, s)| (i.parse().unwrap(), s.parse().unwrap())).unwrap()).collect();
            let order_same = mine.len() == theirs.len() && mine.iter().zip(&theirs).all(|(m, t)| m.index == t.0);
            if !order_same {
                ok = false;
                eprintln!("FAIL {q:?}: ours {:?}\n  fuse.js {:?}", mine.iter().take(5).map(|h| (h.index, h.score)).collect::<Vec<_>>(), &theirs[..theirs.len().min(5)]);
                continue;
            }
            for (m, t) in mine.iter().zip(&theirs) {
                hits += 1;
                exact += (m.score.to_bits() == t.1.to_bits()) as usize;
                max_diff = max_diff.max((m.score - t.1).abs());
            }
        }
        same_order += ok as usize;
    }
    eprintln!(
        "fuse: queries {}, items {}, same hits and order {same_order}; hits {hits}, scores bit-equal {exact}, max difference {max_diff:e}",
        queries.len(),
        items.len()
    );
    assert_eq!(same_order, queries.len());
    assert!(max_diff <= FUSE_TOLERANCE);
}

const PY_TRANSPOSE: &str = r#"
import sys
from rapidfuzz.distance import OSA as O, DamerauLevenshtein as D
for l in sys.stdin.read().split("\n"):
    if not l: continue
    a, b = (bytes.fromhex(x).decode() for x in l.split("\t"))
    print(O.distance(a, b), D.distance(a, b))
"#;

/// Random strings over small alphabets with non-ASCII chars, 0 to 299 chars (up to five 64-bit
/// blocks), the second often the first with adjacent swaps: OSA and Damerau-Levenshtein equal.
#[test]
fn transpositions_equal_rapidfuzz_on_random_strings() {
    if skip() {
        return;
    }
    let alphabet = ['a', 'b', 'c', 'd', 'é', 'ß', '가', '나', '😀', ' '];
    let mut rng = Rng::new(2026);
    let mut pairs = Vec::new();
    for k in 0..4000 {
        let size = 2 + rng.below(alphabet.len() - 1);
        let word = |n: usize, rng: &mut Rng| -> String { (0..n).map(|_| alphabet[rng.below(size)]).collect() };
        let a = word(rng.below(300), &mut rng);
        let mut b: Vec<char> = if k % 2 == 0 { a.chars().collect() } else { word(rng.below(300), &mut rng).chars().collect() };
        for _ in 0..rng.below(8) {
            if b.len() > 1 {
                let i = rng.below(b.len() - 1);
                b.swap(i, i + 1);
            }
        }
        pairs.push((a, b.into_iter().collect::<String>()));
    }
    let input: Vec<String> = pairs.iter().map(|(a, b)| format!("{}\t{}", hex(a), hex(b))).collect();
    let theirs = batch(&python(), &["-I", "-c", PY_TRANSPOSE], &input);
    let (mut long, mut wrong) = (0, 0);
    for ((a, b), row) in pairs.iter().zip(&theirs) {
        long += (a.chars().count().max(b.chars().count()) > 64) as usize;
        let mine = format!("{} {}", fz::osa(a, b), fz::damerau_levenshtein(a, b));
        if mine != *row {
            wrong += 1;
            eprintln!("FAIL ({a:?}, {b:?}): ours {mine}, rapidfuzz {row}");
        }
    }
    eprintln!("random pairs {}, longer than 64 chars {long}, unequal {wrong}", pairs.len());
    assert_eq!(wrong, 0);
}
