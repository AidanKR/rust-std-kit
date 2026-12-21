//! `cargo run --release -p stdkit-hangul --example bench`: the same work in Rust and in
//! es-hangul (Node, from `.refs/npm-hangul`), timed inside each process, best of 5.
use std::time::Instant;
use stdkit_hangul::*;

const NODE: &str = r#"
const h = require("es-hangul");
const all = Array.from({ length: 11172 }, (_, i) => String.fromCharCode(0xac00 + i)).join("");
const text = (all + " 프론트엔드 개발자 ").repeat(20);
const best = (f) => { let b = Infinity; for (let i = 0; i < 5; i++) { const t = performance.now(); f(); b = Math.min(b, performance.now() - t); } return b; };
const r = [
  best(() => h.disassemble(text)),
  best(() => h.getChoseong(text)),
  best(() => h.assemble([h.disassemble(text.slice(0, 20000))])),
  best(() => { for (const w of all) h.josa(w, "을/를"); }),
  best(() => { for (let n = 0; n < 100000; n++) h.numberToHangul(n * 7919); }),
  best(() => h.convertHangulToQwerty(text)),
  best(() => h.standardizePronunciation(text.slice(0, 20000))),
  best(() => h.romanize(text.slice(0, 20000))),
];
console.log(r.map((x) => x.toFixed(2)).join(" "));
"#;

fn best(mut f: impl FnMut()) -> f64 {
    (0..5)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .fold(f64::INFINITY, f64::min)
}

fn main() {
    let all: String = ('\u{AC00}'..='\u{D7A3}').collect();
    let text = format!("{all} 프론트엔드 개발자 ").repeat(20);
    let syllables: Vec<String> = all.chars().map(String::from).collect();
    let head: String = text.chars().take(20000).collect();
    let ours = [
        best(|| drop(std::hint::black_box(disassemble(&text)))),
        best(|| drop(std::hint::black_box(get_choseong(&text, false)))),
        best(|| drop(std::hint::black_box(assemble(&[&disassemble(&head)])))),
        best(|| syllables.iter().for_each(|w| drop(std::hint::black_box(josa(w, Josa::EulReul))))),
        best(|| (0..100_000u64).for_each(|n| drop(std::hint::black_box(number_to_hangul((n * 7919) as f64, false))))),
        best(|| drop(std::hint::black_box(convert_hangul_to_qwerty(&text)))),
        best(|| drop(std::hint::black_box(standardize_pronunciation(&head, true)))),
        best(|| drop(std::hint::black_box(romanize(&head)))),
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs/npm-hangul");
    let out = std::process::Command::new("node").args(["-e", NODE]).current_dir(dir).output().expect("node");
    let theirs: Vec<f64> = String::from_utf8(out.stdout).unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect();
    let names = [
        "disassemble (223,560 chars)",
        "get_choseong (223,560 chars)",
        "assemble (20,000 chars, disassembled)",
        "josa (11,172 one-syllable words)",
        "number_to_hangul (100,000 numbers)",
        "convert_hangul_to_qwerty (223,560 chars)",
        "standardize_pronunciation (20,000 chars)",
        "romanize (20,000 chars)",
    ];
    for i in 0..names.len() {
        println!("{:40} ours {:>9.2} ms  es-hangul {:>9.2} ms  {:.1}x", names[i], ours[i], theirs[i], theirs[i] / ours[i]);
    }
}
