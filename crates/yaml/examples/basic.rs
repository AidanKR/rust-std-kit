//! `cargo run -p stdkit-yaml --example basic`
fn main() {
    let y = stdkit_yaml::load("server:\n  host: example.com\n  port: 8080\n").unwrap();
    println!("port = {:?}", y["server"]["port"].as_i64());
    print!("{}", stdkit_yaml::dump(&y));
}
