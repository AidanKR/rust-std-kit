//! `cargo run -p stdkit-hangul --example basic`
use stdkit_hangul::*;

fn main() {
    println!("{}", disassemble("값이 비싸다"));
    println!("{}", assemble(&["안녕하", "ㅅ", "ㅔ요"]).unwrap());
    println!("{}", get_choseong("프론트엔드 개발자", false));
    println!("{} / {}", josa("사과", Josa::EulReul), josa("URL", Josa::IGa));
    println!("{}", amount_to_hangul("1,234,000원").unwrap());
    println!("{} / {}", susa(21, true).unwrap(), days(15).unwrap());
}
