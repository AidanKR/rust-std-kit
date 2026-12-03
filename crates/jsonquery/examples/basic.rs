//! `cargo run -p stdkit-jsonquery --example basic`
fn main() {
    let doc = stdkit_json::from_str(r#"{"users": [{"name": "Ada", "age": 36}, {"name": "Linus", "age": 28}]}"#).unwrap();
    let names = stdkit_jsonquery::jsonpath(&doc, "$.users[?@.age > 30].name").unwrap();
    println!("{names:?}");
    println!("{}", stdkit_jsonquery::jmespath(&doc, "sort_by(users, &age)[-1].name").unwrap());
}
