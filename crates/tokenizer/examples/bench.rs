//! Times loading and token counting against Python `tiktoken` 0.14.0 and Hugging Face
//! `tokenizers` 0.23.3 (both have Rust cores) on Mozilla Readability's 130 test pages
//! (raw HTML as text), each timed in-process, single thread, tool start-up excluded.
//!
//! `cargo run --release -p stdkit-tokenizer --example bench`
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use stdkit_tokenizer::{Encoding, HfTokenizer, Tiktoken};

const ROUNDS: usize = 3;

fn best<T>(f: impl Fn() -> T) -> (f64, T) {
    let mut b = f64::MAX;
    let mut out = None;
    for _ in 0..ROUNDS {
        let t = Instant::now();
        let v = f();
        b = b.min(t.elapsed().as_secs_f64());
        out = Some(v);
    }
    (b, out.unwrap())
}

fn main() {
    let refs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs");
    let dir = refs.join("readability/test/test-pages");
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path().join("source.html")).collect();
    pages.sort();
    let texts: Vec<String> = pages.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
    let mb = texts.iter().map(String::len).sum::<usize>() as f64 / 1e6;
    let list = pages.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
    let openai = refs.join("tokenizers/openai");
    let qwen = refs.join("tokenizers/hf/qwen2.5-7b/tokenizer.json");

    let (load_o, o200k) = best(|| Tiktoken::load_from_dir(Encoding::O200kBase, &openai).unwrap());
    let (count_o, n_o) = best(|| texts.iter().map(|t| o200k.count(t)).sum::<usize>());
    let (load_q, qw) = best(|| HfTokenizer::from_file(&qwen).unwrap());
    let (count_q, n_q) = best(|| texts.iter().map(|t| qw.encode(t, false).len()).sum::<usize>());

    let py = format!(
        "import sys,time,os\nos.environ['TIKTOKEN_CACHE_DIR']=sys.argv[2]\nimport tiktoken\nfrom tiktoken_ext.openai_public import o200k_base\nfrom tokenizers import Tokenizer\nh=[open(p).read() for p in sys.argv[1].split('\\n')]\n\
def best(f):\n b=1e9\n for _ in range({ROUNDS}):\n  t=time.perf_counter(); v=f(); b=min(b,time.perf_counter()-t)\n return b,v\n\
lo,e=best(lambda: tiktoken.core.Encoding(**o200k_base()))\n\
co,no=best(lambda: sum(len(e.encode_ordinary(x)) for x in h))\n\
lq,q=best(lambda: Tokenizer.from_file(sys.argv[3]))\n\
cq,nq=best(lambda: sum(len(q.encode(x, add_special_tokens=False).ids) for x in h))\n\
print(lo,co,no,lq,cq,nq)"
    );
    let out = Command::new(refs.join("json-repair-venv/bin/python"))
        .args(["-I", "-c", &py, &list, refs.join("tiktoken-cache").to_str().unwrap(), qwen.to_str().unwrap()])
        .env("TOKENIZERS_PARALLELISM", "false")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let v: Vec<f64> = String::from_utf8(out.stdout).unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect();
    assert_eq!(v[2] as usize, n_o, "o200k token totals differ");
    assert_eq!(v[5] as usize, n_q, "qwen token totals differ");
    println!("{} pages, {mb:.1} MB, best of {ROUNDS}; o200k {n_o} tokens, qwen {n_q} tokens (equal to the tools)", pages.len());
    let rows = [
        ("load o200k_base", load_o, v[0]),
        ("count o200k_base", count_o, v[1]),
        ("load qwen2.5 tokenizer.json", load_q, v[3]),
        ("count qwen2.5", count_q, v[4]),
    ];
    println!("{:28} {:>10} {:>10} {:>8}", "", "stdkit", "python", "ratio");
    for (name, ours, tool) in rows {
        println!("{name:28} {:>8.1}ms {:>8.1}ms {:>7.2}x", ours * 1e3, tool * 1e3, tool / ours);
    }
}
