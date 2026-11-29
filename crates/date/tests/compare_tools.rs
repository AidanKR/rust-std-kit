//! Compares with Python `dateparser` 1.5.1 and npm `chrono-node` 2.10.3 (both in UTC, run
//! live from `<workspace>/.refs`) on seeded phrases of 23 kinds at 5 reference times.
//!
//! * Every phrase: ours equals dateparser (value, or both reject), except `month_year`,
//!   where ours is the 1st of the month at 00:00 (dateparser keeps the reference's day).
//! * Where dateparser and chrono give the same date, ours gives it too.
//! * In sentences, `find` returns exactly the embedded phrase.
//!
//! Set `STDKIT_SKIP_DATE_TOOLS=1` to skip; otherwise missing tools fail the test.

mod common;

use std::collections::BTreeMap;

use common::*;
use stdkit_date::{find, parse};

#[test]
fn equals_dateparser_and_agreed_dates() {
    if skip() {
        return;
    }
    let phrases = phrases();
    let refs = references();
    let mut cases = Vec::new();
    for r in &refs {
        for (cat, s) in &phrases {
            cases.push((*r, *cat, s.clone()));
        }
    }
    let input: Vec<String> = cases.iter().map(|(r, _, s)| format!("{r}\t{}", hex(s))).collect();
    let dp = batch(&python(), &["-I", "-c", PY_PARSE], &input);
    let ch = batch("node".as_ref(), &["-e", JS_PARSE, chrono_module().to_str().unwrap()], &input);
    // category -> [cases, ours == dateparser, ours == chrono, dateparser == chrono (date), ours date == agreed date]
    let mut table: BTreeMap<&str, [usize; 5]> = BTreeMap::new();
    let mut bad = Vec::new();
    for ((r, cat, s), (d, c)) in cases.iter().zip(dp.iter().zip(&ch)) {
        let ours = parse(s, *r).map_or("-".to_string(), |p| p.value.to_string());
        let row = table.entry(cat).or_default();
        row[0] += 1;
        row[1] += (ours == *d) as usize;
        row[2] += (ours == *c) as usize;
        let agreed = d != "-" && c != "-" && d[..10] == c[..10];
        row[3] += agreed as usize;
        if agreed {
            row[4] += (ours.get(..10) == Some(&d[..10])) as usize;
        }
        let expected_ok = if *cat == "month_year" {
            ours.get(..7) == c.get(..7) && ours.ends_with("-01 00:00:00")
        } else {
            ours == *d
        };
        if !expected_ok || (agreed && ours.get(..10) != Some(&d[..10])) {
            bad.push(format!("{cat} {s:?} at {r}: ours {ours}, dateparser {d}, chrono {c}"));
        }
    }
    eprintln!("{:<18} {:>6} {:>10} {:>8} {:>10} {:>12}", "kind", "cases", "=dateparser", "=chrono", "tools agree", "ours agrees");
    let mut total = [0usize; 5];
    for (cat, row) in &table {
        eprintln!("{cat:<18} {:>6} {:>10} {:>8} {:>10} {:>12}", row[0], row[1], row[2], row[3], row[4]);
        for k in 0..5 {
            total[k] += row[k];
        }
    }
    eprintln!("{:<18} {:>6} {:>10} {:>8} {:>10} {:>12}", "all", total[0], total[1], total[2], total[3], total[4]);
    for b in bad.iter().take(30) {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty(), "{} cases differ", bad.len());
}

const JS_FIND: &str = r#"
const c = require(process.argv[1]); const fs = require("fs");
const out = [];
for (const l of fs.readFileSync(0, "utf8").split("\n").slice(0, -1)) {
  const [ref, h] = l.split("\t"); const s = Buffer.from(h, "hex").toString("utf8");
  const [Y, M, D, H, Mi, S] = ref.split(/[- :]/).map(Number);
  out.push(Buffer.from(JSON.stringify(c.parse(s, new Date(Y, M - 1, D, H, Mi, S)).map(r => r.text)), "utf8").toString("hex"));
}
process.stdout.write(out.join("\n") + "\n");
"#;

#[test]
fn find_returns_the_embedded_phrase() {
    if skip() {
        return;
    }
    let r = references()[0];
    let frames = ["Let's meet {} if that works.", "The report was due {}.", "{} - please confirm", "Reminder: call Sam {}, thanks"];
    let mut cases = Vec::new();
    for (k, (cat, s)) in phrases().into_iter().enumerate() {
        if cat == "month_year" {
            continue;
        }
        cases.push((cat, s.clone(), frames[k % frames.len()].replace("{}", &s)));
    }
    let input: Vec<String> = cases.iter().map(|(_, _, t)| format!("{r}\t{}", hex(t))).collect();
    let ch = batch("node".as_ref(), &["-e", JS_FIND, chrono_module().to_str().unwrap()], &input);
    let (mut ours_ok, mut chrono_ok, mut bad) = (0, 0, Vec::new());
    for ((cat, s, text), c) in cases.iter().zip(&ch) {
        let found: Vec<&str> = find(text, r).iter().map(|f| &text[f.start..f.end]).collect();
        let theirs = String::from_utf8((0..c.len()).step_by(2).map(|i| u8::from_str_radix(&c[i..i + 2], 16).unwrap()).collect()).unwrap();
        chrono_ok += (theirs == format!("[{:?}]", s)) as usize;
        if found == [s.as_str()] {
            ours_ok += 1;
        } else {
            bad.push(format!("{cat} in {text:?}: ours {found:?}, chrono {theirs}"));
        }
    }
    eprintln!("find: sentences {}, exactly the phrase: ours {ours_ok}, chrono {chrono_ok}", cases.len());
    for b in bad.iter().take(20) {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty(), "{} sentences differ", bad.len());
}



fn unhex(s: &str) -> String {
    String::from_utf8((0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()).unwrap()
}

/// Why a span both tools find is not ours, when the reason is one of the known kinds.
fn known_miss(text: &str, ours: &[(&str, String)]) -> Option<&'static str> {
    let digits = |p: &str| !p.is_empty() && p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit());
    if text == "sat" {
        return Some("the verb \"sat\" taken for Saturday");
    }
    if let Some((a, b)) = text.split_once('/').filter(|(a, b)| digits(a) && digits(b)) {
        let _ = (a, b);
        return Some("number/number without a year (24/7, 4.2.7/4.3.3, 25/11)");
    }
    if text.split(['–', '-']).count() == 2 && text.split(['–', '-']).all(digits) {
        return Some("a number range (10–12)");
    }
    if text.to_lowercase().starts_with("in ") && text[3..].starts_with(|c: char| c.is_ascii_digit()) && text.ends_with('D') {
        return Some("\"in 3D\"");
    }
    let lower = text.to_lowercase();
    if let Some(rest) = lower.strip_prefix("about ")
        && ours.iter().any(|(t, _)| t.to_lowercase() == rest)
    {
        return Some("tools include a leading \"about\"");
    }
    None
}

#[test]
fn real_text_spans_both_tools_find() {
    if skip() {
        return;
    }
    let r = references()[0];
    let lines = page_lines();
    let input: Vec<String> = lines.iter().map(|l| hex(l)).collect();
    let dp = batch(&python(), &["-I", "-c", PY_SEARCH], &input);
    let ch = batch("node".as_ref(), &["-e", JS_SEARCH, chrono_module().to_str().unwrap()], &input);
    let (mut agreed, mut found, mut same_date, mut tools_same_date, mut ours_total) = (0, 0, 0, 0, 0);
    let mut known: BTreeMap<&str, usize> = BTreeMap::new();
    let mut bad = Vec::new();
    for ((line, d), c) in lines.iter().zip(&dp).zip(&ch) {
        let d = stdkit_json_lite(&unhex(d));
        let c = stdkit_json_lite(&unhex(c));
        let ours: Vec<(&str, String)> = find(line, r).iter().map(|f| (&line[f.start..f.end], f.parsed.value.to_string())).collect();
        ours_total += ours.len();
        for (text, dv) in &d {
            let Some((_, cv)) = c.iter().find(|(t, _)| t == text) else { continue };
            agreed += 1;
            match ours.iter().find(|(t, _)| t == text) {
                Some((_, ov)) => {
                    found += 1;
                    if dv[..10] == cv[..10] {
                        tools_same_date += 1;
                        same_date += (ov[..10] == dv[..10]) as usize;
                        if ov[..10] != dv[..10] {
                            bad.push(format!("{text:?}: ours {ov}, both tools {dv} / {cv}"));
                        }
                    }
                }
                None => match known_miss(text, &ours) {
                    Some(why) => *known.entry(why).or_default() += 1,
                    None => bad.push(format!("{text:?} in {line:?}: not found (ours {ours:?})")),
                },
            }
        }
    }
    eprintln!(
        "real text: lines {}, spans both tools find {agreed}, ours the same span {found}; where both give one date ({tools_same_date}) ours gives it {same_date}; ours finds {ours_total} spans in all",
        lines.len()
    );
    for (why, n) in &known {
        eprintln!("  not ours, {why}: {n}");
    }
    for b in bad.iter().take(25) {
        eprintln!("FAIL {}", b.chars().take(300).collect::<String>());
    }
    assert!(bad.is_empty(), "{} spans differ", bad.len());
}

/// `[["text", "value"], ...]` from the tool scripts.
fn stdkit_json_lite(s: &str) -> Vec<(String, String)> {
    let v = stdkit_json::from_str(s).unwrap();
    v.as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_str().unwrap().to_string())).collect()
}
