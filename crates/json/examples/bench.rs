//! Times parse and compact serialise against Python `json` (C accelerator) and node
//! `JSON.parse` / `JSON.stringify` on three Hugging Face `tokenizer.json` files (10.8 MB),
//! each timed in-process, tool start-up excluded. Compact output sizes are compared.
//!
//! `cargo run --release -p stdkit-json --example bench`
use std::path::Path;
use std::process::Command;
use std::time::Instant;

const ROUNDS: usize = 5;

fn main() {
    let refs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs");
    let files: Vec<String> = ["qwen2.5-7b", "mistral-7b-v0.3", "phi-3.5-mini"]
        .iter()
        .map(|m| refs.join(format!("tokenizers/hf/{m}/tokenizer.json")).display().to_string())
        .collect();
    let texts: Vec<String> = files.iter().map(|f| std::fs::read_to_string(f).unwrap()).collect();
    let mb = texts.iter().map(String::len).sum::<usize>() as f64 / 1e6;
    let (mut parse, mut ser) = (f64::MAX, f64::MAX);
    let mut out_len = 0;
    for _ in 0..ROUNDS {
        let t = Instant::now();
        let vals: Vec<stdkit_json::Value> = texts.iter().map(|s| stdkit_json::from_str(s).unwrap()).collect();
        parse = parse.min(t.elapsed().as_secs_f64());
        let t = Instant::now();
        out_len = vals.iter().map(|v| stdkit_json::to_string(v).len()).sum();
        ser = ser.min(t.elapsed().as_secs_f64());
    }
    let list = files.join("\n");
    let py = format!(
        "import sys,time,json\nh=[open(p,encoding='utf-8').read() for p in sys.argv[1].split('\\n')]\nbp=bs=1e9\n\
for _ in range({ROUNDS}):\n t=time.perf_counter(); v=[json.loads(x) for x in h]; bp=min(bp,time.perf_counter()-t)\n\
 t=time.perf_counter(); o=[json.dumps(x,ensure_ascii=False,separators=(',',':')) for x in v]; bs=min(bs,time.perf_counter()-t)\n\
print(bp,bs,sum(len(x.encode()) for x in o))"
    );
    let js = format!(
        "const fs=require('fs');const h=process.argv[1].split('\\n').map(p=>fs.readFileSync(p,'utf8'));let bp=1e9,bs=1e9,n=0;\
for(let r=0;r<{ROUNDS};r++){{let t=process.hrtime.bigint();const v=h.map(x=>JSON.parse(x));bp=Math.min(bp,Number(process.hrtime.bigint()-t)/1e9);\
t=process.hrtime.bigint();const o=v.map(x=>JSON.stringify(x));bs=Math.min(bs,Number(process.hrtime.bigint()-t)/1e9);n=o.reduce((a,s)=>a+Buffer.byteLength(s),0)}}console.log(bp,bs,n)"
    );
    let run = |prog: &Path, args: &[&str]| -> Vec<f64> {
        let out = Command::new(prog).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect()
    };
    let p = run(&refs.join("json-repair-venv/bin/python"), &["-I", "-c", &py, &list]);
    let j = run(Path::new("node"), &["-e", &js, &list]);
    println!("3 files, {mb:.1} MB, best of {ROUNDS}; compact output bytes: ours {out_len}, python {}, node {}", p[2], j[2]);
    println!("{:10} {:>10} {:>22} {:>22}", "", "stdkit", "python json (C)", "node");
    for (name, o, pv, jv) in [("parse", parse, p[0], j[0]), ("serialise", ser, p[1], j[1])] {
        println!("{name:10} {:>8.1}ms {:>12.1}ms ({:5.2}x) {:>12.1}ms ({:5.2}x)", o * 1e3, pv * 1e3, pv / o, jv * 1e3, jv / o);
    }
}
