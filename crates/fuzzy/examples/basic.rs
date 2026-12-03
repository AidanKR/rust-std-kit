//! `cargo run -p stdkit-fuzzy --example basic`
fn main() {
    let commands = ["cargo build", "cargo clippy", "cargo test", "cargo doc"];
    println!("{:?}", stdkit_fuzzy::extract_one("cargo clipy", &commands));
    println!("wratio = {}", stdkit_fuzzy::wratio("New York", "new york city"));
    println!("levenshtein = {}", stdkit_fuzzy::levenshtein("clipy", "clippy"));
}
