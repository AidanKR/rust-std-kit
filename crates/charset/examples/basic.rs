//! `cargo run -p stdkit-charset --example basic`
fn main() {
    // "안녕하세요" in CP949
    let bytes = [0xBE, 0xC8, 0xB3, 0xE7, 0xC7, 0xCF, 0xBC, 0xBC, 0xBF, 0xE4];
    println!("{:?}", stdkit_charset::decode_with(&bytes, "cp949"));
    // UTF-8 input is reported as utf-8; legacy bytes get a Python codec name
    let d = stdkit_charset::detect("Привет, как дела? Это проверка.".as_bytes());
    println!("{}", d.encoding);
}
