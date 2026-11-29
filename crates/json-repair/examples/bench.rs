//! Times `repair` against Python `json-repair` 0.64.9 and npm `jsonrepair` 3.15.0, in-process,
//! tool start-up excluded. Inputs: Mistral's `tokenizer.json` (2.0 MB) whole (valid JSON), and
//! cut at 60 % (a truncated stream). Each tool's output is parsed and its size reported.
//!
//! `cargo run --release -p stdkit-json-repair --example bench`
use std::path::Path;
use std::process::Command;
use std::time::Instant;

fn main() {
    let refs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs");
    let full = std::fs::read_to_string(refs.join("tokenizers/hf/mistral-7b-v0.3/tokenizer.json")).unwrap();
    let mut cut = full.len() * 6 / 10;
    while !full.is_char_boundary(cut) {
        cut -= 1;
    }
    let dir = std::env::temp_dir();
    let cases = [("valid 2.0 MB", full.clone()), ("cut at 60%", full[..cut].to_string())];
    let mut files = Vec::new();
    for (i, (_, text)) in cases.iter().enumerate() {
        let f = dir.join(format!("stdkit-repair-bench-{i}.json"));
        std::fs::write(&f, text).unwrap();
        files.push(f.display().to_string());
    }
    let list = files.join("\n");
    let py = "import sys,time,json,json_repair\nfor p in sys.argv[1].split('\\n'):\n h=open(p,encoding='utf-8').read(); b=1e9\n for _ in range(3):\n  t=time.perf_counter(); o=json_repair.repair_json(h); b=min(b,time.perf_counter()-t)\n print(b, len(json.dumps(json.loads(o),ensure_ascii=False,separators=(',',':')).encode()))";
    let js = "const {jsonrepair}=require(process.argv[1]);const fs=require('fs');for(const p of process.argv[2].split('\\n')){const h=fs.readFileSync(p,'utf8');let b=1e9,o='';for(let r=0;r<3;r++){const t=process.hrtime.bigint();o=jsonrepair(h);b=Math.min(b,Number(process.hrtime.bigint()-t)/1e9)}console.log(b,Buffer.byteLength(JSON.stringify(JSON.parse(o))))}";
    let run = |prog: &Path, args: &[&str]| -> Vec<Vec<f64>> {
        let out = Command::new(prog).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().lines().map(|l| l.split_whitespace().map(|x| x.parse().unwrap()).collect()).collect()
    };
    let p = run(&refs.join("json-repair-venv/bin/python"), &["-I", "-c", py, &list]);
    let module = refs.join("npm-jsonrepair/node_modules/jsonrepair");
    let j = run(Path::new("node"), &["-e", js, module.to_str().unwrap(), &list]);
    for f in &files {
        std::fs::remove_file(f).ok();
    }
    println!("best of 3; size = compact re-serialised output in bytes");
    for (i, (name, text)) in cases.iter().enumerate() {
        let mut best = f64::MAX;
        let mut size = 0;
        for _ in 0..3 {
            let t = Instant::now();
            let v = stdkit_json_repair::repair_value(text).unwrap();
            best = best.min(t.elapsed().as_secs_f64());
            size = stdkit_json::to_string(&v).len();
        }
        println!("{name:13} stdkit {:8.1} ms (size {size})", best * 1e3);
        println!("{:13} json-repair {:8.1} ms (size {}) {:7.1}x", "", p[i][0] * 1e3, p[i][1], p[i][0] / best);
        println!("{:13} jsonrepair  {:8.1} ms (size {}) {:7.1}x", "", j[i][0] * 1e3, j[i][1], j[i][0] / best);
    }
}
