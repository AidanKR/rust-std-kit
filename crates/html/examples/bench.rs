//! Times HTML → Markdown (vs Python `markdownify`, npm `turndown`) and main-content
//! extraction (vs npm `@mozilla/readability` on jsdom, Python `trafilatura`) on Mozilla
//! Readability's 130 test pages, each timed in-process (tool start-up excluded).
//!
//! `cargo run --release -p stdkit-html --example bench`
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const ROUNDS: usize = 5;

fn main() {
    let refs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs");
    let dir = refs.join("readability/test/test-pages");
    let mut pages: Vec<PathBuf> =
        std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path().join("source.html")).collect();
    pages.sort();
    let html: Vec<String> = pages.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
    let bytes: usize = html.iter().map(String::len).sum();
    let list = pages.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");

    let mut best = f64::MAX;
    for _ in 0..ROUNDS {
        let t = Instant::now();
        let n: usize = html.iter().map(|h| stdkit_html::to_markdown(h).len()).sum();
        best = best.min(t.elapsed().as_secs_f64());
        assert!(n > 0);
    }
    let py = format!(
        "import sys,time\nfrom markdownify import markdownify\nh=[open(p).read() for p in sys.argv[1].split('\\n')]\nb=1e9\nfor _ in range({ROUNDS}):\n t=time.perf_counter()\n for x in h: markdownify(x, heading_style='ATX', bullets='-', strong_em_symbol='*')\n b=min(b,time.perf_counter()-t)\nprint(b)"
    );
    let js = format!(
        "const TD=require(process.argv[1]);const td=new TD({{headingStyle:'atx',bulletListMarker:'-',codeBlockStyle:'fenced',emDelimiter:'*',strongDelimiter:'**',hr:'---'}});const fs=require('fs');const h=process.argv[2].split('\\n').map(p=>fs.readFileSync(p,'utf8'));let b=1e9;for(let r=0;r<{ROUNDS};r++){{const t=process.hrtime.bigint();for(const x of h)td.turndown(x);b=Math.min(b,Number(process.hrtime.bigint()-t)/1e9)}}console.log(b)"
    );
    let time = |prog: &Path, args: &[&str]| -> f64 {
        let out = Command::new(prog).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().parse().unwrap()
    };
    let md = time(&refs.join("json-repair-venv/bin/python"), &["-I", "-c", &py, &list]);
    let module = refs.join("npm-html/node_modules/turndown");
    let td = time(Path::new("node"), &["-e", &js, module.to_str().unwrap(), &list]);
    let mut ex = f64::MAX;
    for _ in 0..ROUNDS {
        let t = Instant::now();
        let n: usize = html.iter().filter_map(|h| stdkit_html::extract(h)).map(|a| a.text.len()).sum();
        ex = ex.min(t.elapsed().as_secs_f64());
        assert!(n > 0);
    }
    let rjs = format!(
        "const m=process.argv[1];const {{JSDOM}}=require(m+'/jsdom');const {{Readability}}=require(m+'/@mozilla/readability');const fs=require('fs');const h=process.argv[2].split('\\n').map(p=>fs.readFileSync(p,'utf8'));let b=1e9;for(let r=0;r<{R2};r++){{const t=process.hrtime.bigint();for(const x of h)new Readability(new JSDOM(x,{{url:'http://fakehost/'}}).window.document).parse();b=Math.min(b,Number(process.hrtime.bigint()-t)/1e9)}}console.log(b)",
        R2 = 2
    );
    let tpy = format!(
        "import sys,time,trafilatura\nh=[open(p).read() for p in sys.argv[1].split('\\n')]\nb=1e9\nfor _ in range({R2}):\n t=time.perf_counter()\n for x in h: trafilatura.extract(x)\n b=min(b,time.perf_counter()-t)\nprint(b)",
        R2 = 2
    );
    let modules = refs.join("npm-html/node_modules");
    let rd = time(Path::new("node"), &["-e", &rjs, modules.to_str().unwrap(), &list]);
    let tf = time(&refs.join("json-repair-venv/bin/python"), &["-I", "-c", &tpy, &list]);
    let mb = bytes as f64 / 1e6;
    println!("{} pages, {mb:.1} MB; ours best of {ROUNDS}, tools best of 5 (markdown) / 2 (extraction)", pages.len());
    let rows = [
        ("to_markdown", "stdkit-html", best, best),
        ("to_markdown", "turndown 7.2.5", td, best),
        ("to_markdown", "markdownify 1.2.4", md, best),
        ("extract", "stdkit-html", ex, ex),
        ("extract", "readability 0.6.0+jsdom", rd, ex),
        ("extract", "trafilatura 2.4.0", tf, ex),
    ];
    for (task, name, s, base) in rows {
        println!("{task:12} {name:24} {:8.1} ms  {:6.1} MB/s  {:5.1}x", s * 1e3, mb / s, s / base);
    }
}
