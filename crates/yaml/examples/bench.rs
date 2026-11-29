//! Times `load` against PyYAML 6.0.3 (`CSafeLoader` = libyaml, and pure-Python `SafeLoader`)
//! and npm `yaml` 2.9.1 `parse`, each timed in-process, tool start-up excluded.
//! Input: PyYAML's `safe_dump` of Phi-3.5's `tokenizer.json` (a large real document), made fresh.
//!
//! `cargo run --release -p stdkit-yaml --example bench`
use std::path::Path;
use std::process::Command;
use std::time::Instant;

fn run(prog: &Path, args: &[&str]) -> String {
    let out = Command::new(prog).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn main() {
    let refs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs");
    let python = refs.join("pyyaml-venv/bin/python");
    let src = refs.join("tokenizers/hf/phi-3.5-mini/tokenizer.json");
    let file = std::env::temp_dir().join("stdkit-yaml-bench.yaml");
    let dump = "import sys,json,yaml\nopen(sys.argv[2],'w').write(yaml.dump(json.load(open(sys.argv[1])),Dumper=yaml.CSafeDumper,allow_unicode=True,sort_keys=False))";
    run(&python, &["-I", "-c", dump, src.to_str().unwrap(), file.to_str().unwrap()]);
    let text = std::fs::read_to_string(&file).unwrap();
    let mb = text.len() as f64 / 1e6;

    let mut ours = f64::MAX;
    let mut keys = 0;
    for _ in 0..5 {
        let t = Instant::now();
        let y = stdkit_yaml::load(&text).unwrap();
        ours = ours.min(t.elapsed().as_secs_f64());
        keys = y["model"]["vocab"].as_map().map_or(0, |m| m.len());
    }
    let py = "import sys,time,yaml\nh=open(sys.argv[1],encoding='utf-8').read()\ndef best(L,n):\n b=1e9\n for _ in range(n):\n  t=time.perf_counter(); v=yaml.load(h,Loader=L); b=min(b,time.perf_counter()-t)\n return b,len(v['model']['vocab'])\nc,k=best(yaml.CSafeLoader,3)\np,_=best(yaml.SafeLoader,1)\nprint(c,p,k)";
    let p: Vec<f64> = run(&python, &["-I", "-c", py, file.to_str().unwrap()]).split_whitespace().map(|x| x.parse().unwrap()).collect();
    let module = refs.join("npm-yaml/node_modules/yaml");
    let js = "const Y=require(process.argv[1]);const h=require('fs').readFileSync(process.argv[2],'utf8');let b=1e9,k=0;for(let r=0;r<3;r++){const t=process.hrtime.bigint();const v=Y.parse(h,{maxAliasCount:-1});b=Math.min(b,Number(process.hrtime.bigint()-t)/1e9);k=Object.keys(v.model.vocab).length}console.log(b,k)";
    let j: Vec<f64> = run(Path::new("node"), &["-e", js, module.to_str().unwrap(), file.to_str().unwrap()]).split_whitespace().map(|x| x.parse().unwrap()).collect();
    std::fs::remove_file(&file).ok();
    println!("{mb:.1} MB YAML; model.vocab entries: ours {keys}, PyYAML {}, npm yaml {}", p[2], j[1]);
    println!("stdkit-yaml (best of 5)          {:>9.1} ms", ours * 1e3);
    println!("PyYAML CSafeLoader (best of 3)   {:>9.1} ms  {:6.2}x", p[0] * 1e3, p[0] / ours);
    println!("npm yaml 2.9.1 (best of 3)       {:>9.1} ms  {:6.2}x", j[0] * 1e3, j[0] / ours);
    println!("PyYAML SafeLoader (1 run)        {:>9.1} ms  {:6.2}x", p[1] * 1e3, p[1] / ours);
}
