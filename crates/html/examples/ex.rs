//! Prints the extracted article as Markdown: `cargo run -p stdkit-html --example ex -- page.html`.
fn main() {
    let path = std::env::args().nth(1).expect("usage: ex <file.html>");
    let html = std::fs::read_to_string(path).expect("read file");
    match stdkit_html::extract(&html) {
        Some(a) => println!("# {}\n\n{}", a.title, a.markdown),
        None => eprintln!("no content"),
    }
}
