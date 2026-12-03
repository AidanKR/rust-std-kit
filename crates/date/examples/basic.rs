//! `cargo run -p stdkit-date --example basic`
fn main() {
    let now = stdkit_date::DateTime::new(2026, 11, 30, 9, 41, 0).unwrap();
    println!("{:?}", stdkit_date::parse("next friday at 5pm", now).map(|p| p.value));
    for f in stdkit_date::find("Let's meet tomorrow at noon, or 3 days later.", now) {
        println!("{f:?}");
    }
}
