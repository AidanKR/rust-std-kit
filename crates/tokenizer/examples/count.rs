//! Counts tokens of stdin for a model: `echo hi | cargo run -p stdkit-tokenizer --example count -- gpt-4o`.
use std::io::Read;

fn main() {
    let model = std::env::args().nth(1).unwrap_or_else(|| "gpt-4o".to_string());
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).expect("read stdin");
    match stdkit_tokenizer::count(&model, &text) {
        Ok(n) => println!("{n}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
