//! BOMs, UTF-16/32 without BOM, and decoding round trips.

use stdkit_charset::{decode_with, detect};

#[test]
fn byte_order_marks() {
    assert_eq!(detect(b"\xef\xbb\xbfhi").encoding, "utf-8-sig");
    assert_eq!(detect(b"\xff\xfeh\x00i\x00").encoding, "utf-16");
    assert_eq!(detect(b"\xfe\xff\x00h\x00i").encoding, "utf-16");
    assert_eq!(detect(b"\xff\xfe\x00\x00h\x00\x00\x00").encoding, "utf-32");
    assert_eq!(decode_with(b"\xef\xbb\xbfhi", "utf-8-sig").unwrap(), "hi");
}

#[test]
fn utf16_and_utf32_without_bom() {
    let le: Vec<u8> = "plain text, more text".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let be: Vec<u8> = "plain text, more text".encode_utf16().flat_map(u16::to_be_bytes).collect();
    assert_eq!(detect(&le).encoding, "utf-16-le");
    assert_eq!(detect(&be).encoding, "utf-16-be");
    let le32: Vec<u8> = "plain text".chars().flat_map(|c| (c as u32).to_le_bytes()).collect();
    assert_eq!(detect(&le32).encoding, "utf-32-le");
    assert_eq!(decode_with(&le32, "utf-32-le").unwrap(), "plain text");
}

#[test]
fn single_byte_round_trips() {
    // every byte a table defines decodes to one char; undefined bytes fail
    let all: Vec<u8> = (0u8..=255).collect();
    assert_eq!(decode_with(&all, "iso8859-1").unwrap().chars().count(), 256);
    assert!(decode_with(&[0x81], "cp1252").is_none());
    assert_eq!(decode_with(&[0xE0, 0xEF], "cp1251").unwrap(), "ап");
    assert_eq!(decode_with(&[0xC1, 0xD0], "koi8-r").unwrap(), "ап");
    assert!(decode_with(b"x", "shift_jis").is_none());
}

#[test]
fn utf8_and_ascii() {
    assert_eq!(detect(b"").encoding, "ascii");
    assert_eq!(detect("日本語".as_bytes()).encoding, "utf-8");
    // invalid UTF-8 is not UTF-8
    assert_ne!(detect(b"\xc3\x28 and more text").encoding, "utf-8");
}
