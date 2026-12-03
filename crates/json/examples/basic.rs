//! `cargo run -p stdkit-json --example basic`
fn main() {
    let v = stdkit_json::from_str(r#"{"model": {"name": "gpt-4o", "ctx": 128000}}"#).unwrap();
    println!("ctx = {:?}", v["model"]["ctx"].as_i64());
    println!("missing = {:?}", v["model"]["nope"]); // missing keys are Null
    println!("{}", stdkit_json::to_string_pretty(&v));
}
