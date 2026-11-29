//! Prints the Markdown for an HTML file: `cargo run -p stdkit-html --example md -- page.html`.
fn main() {
    let path = std::env::args().nth(1).expect("usage: md <file.html>");
    let html = std::fs::read_to_string(path).expect("read file");
    println!("{}", stdkit_html::to_markdown(&html));
}
