//! `cargo run -p stdkit-split --example basic`
fn main() {
    let text = "First paragraph about Rust.\n\nSecond paragraph, a bit longer, about splitting text for RAG.";
    for c in stdkit_split::RecursiveSplitter::new(40, 10).split(text) {
        println!("[{c}]");
    }
    let words = |s: &str| s.split_whitespace().count();
    println!("{:?}", stdkit_split::semchunk(text, 6, &words));
}
