use super::support::{field, to_tsv};
use iqleb_core::{CodePage, InputEncoding};

const HIGH_BYTES: &str = include_str!("../fixtures/code-pages/high_bytes.txt");

fn pages() -> impl Iterator<Item = (CodePage, Vec<(u8, Option<char>)>)> {
    HIGH_BYTES.lines().map(|line| {
        let mut words = line.split(' ');
        let page = CodePage::parse(words.next().unwrap()).unwrap();
        let bytes = (0x80..=0xFF)
            .zip(words)
            .map(|(byte, code)| {
                let code = u32::from_str_radix(code, 16).ok();
                (byte, code.and_then(char::from_u32))
            })
            .collect();
        (page, bytes)
    })
}

#[test]
fn every_page_decodes_its_high_bytes() {
    let mut seen = Vec::new();
    for (page, bytes) in pages() {
        assert_eq!(bytes.len(), 128, "{page}");
        let (raw, text): (Vec<u8>, String) = bytes
            .into_iter()
            .filter_map(|(byte, decoded)| Some((byte, decoded?)))
            .unzip();
        let input = [b"id,text\n1,x", &raw[..], b"x\n"].concat();
        assert_eq!(
            to_tsv("page.csv", input, Some(InputEncoding::CodePage(page))).unwrap(),
            format!("id\ttext\n1\tx{text}x\n"),
            "{page}"
        );
        seen.push(page);
    }
    assert_eq!(seen, CodePage::ALL);
}

#[test]
fn every_byte_a_page_leaves_undefined_is_refused_by_name() {
    for (page, bytes) in pages() {
        for (byte, _) in bytes.into_iter().filter(|(_, decoded)| decoded.is_none()) {
            let input = [b"id,text\n1,x", &[byte][..], b"\n"].concat();
            let error = to_tsv("page.csv", input, Some(InputEncoding::CodePage(page))).unwrap_err();
            assert_eq!(
                field(&error, "byte"),
                Some(format!("0x{byte:02X}")),
                "{error}"
            );
            assert_eq!(field(&error, "offset").as_deref(), Some("11"), "{error}");
        }
    }
}
