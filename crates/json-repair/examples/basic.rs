//! `cargo run -p stdkit-json-repair --example basic`
fn main() {
    let llm = "Sure! ```json\n{name: 'Ada', tags: ['math', 'code',], done: True\n```";
    println!("{}", stdkit_json_repair::repair(llm).unwrap());
    let partial = stdkit_json_repair::parse_partial(r#"{"items": [1, 2, 3"#, &Default::default()).unwrap();
    println!("{partial:?}");
}
