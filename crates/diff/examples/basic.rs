//! `cargo run -p stdkit-diff --example basic`
fn main() {
    let old = "fn main() {\n    println!(\"hi\");\n}\n";
    let new = "fn main() {\n    println!(\"hello\");\n}\n";
    let d = stdkit_diff::diff(old, new);
    print!("{d}");
    // a diff with a wrong line number still applies
    let llm = "@@ -40,3 +40,3 @@\n fn main() {\n-    println!(\"hi\");\n+    println!(\"hello\");\n";
    assert_eq!(stdkit_diff::apply(old, llm).unwrap(), new);
    println!("applied");
}
