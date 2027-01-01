use super::support::*;
use crate::common::rich::base64 as encode;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const LIMIT: usize = 8 * 1024 * 1024;

fn decode(text: &str) -> Vec<u8> {
    let mut output = Vec::new();
    let mut accumulator = 0u32;
    let mut bits = 0u32;
    for byte in text.bytes().filter(|&byte| byte != b'=') {
        let value = ALPHABET.iter().position(|&symbol| symbol == byte).unwrap() as u32;
        accumulator = accumulator << 6 | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((accumulator >> bits) as u8);
            accumulator &= (1 << bits) - 1;
        }
    }
    output
}

fn embedded_png_of(size: usize) -> usize {
    let mut bytes = decode(PNG);
    bytes.resize(size, 0);
    let document = eml(message(
        "Content-Type: multipart/related; boundary=b\n",
        &format!(
            "--b\nContent-Type: text/html\n\n<img src=\"cid:big\">\n--b\nContent-Type: image/png\nContent-ID: <big>\nContent-Transfer-Encoding: base64\n\n{}\n--b--\n",
            encode(&bytes)
        ),
    ));
    document.media.len()
}

#[test]
fn a_png_of_exactly_the_embedding_limit_is_embedded() {
    assert_eq!(embedded_png_of(LIMIT), 1);
}

#[test]
fn a_png_one_byte_over_the_embedding_limit_is_not_embedded() {
    assert_eq!(embedded_png_of(LIMIT + 1), 0);
}
