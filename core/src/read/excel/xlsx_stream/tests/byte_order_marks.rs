use super::support::*;

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

fn with_bom(part: &[u8]) -> Vec<u8> {
    [UTF8_BOM, part].concat()
}

const SMALL_TABLE: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2"><si><t>name</t></si><si><t>val</t></si></sst>"#;

#[test]
fn a_byte_order_mark_before_the_shared_string_table_is_ignored() {
    assert_eq!(resolved(&with_bom(SMALL_TABLE)).unwrap(), ["name", "val"]);
}

#[test]
fn a_byte_order_mark_and_whitespace_before_the_declaration_is_ignored() {
    let part = [UTF8_BOM, b"\r\n  ", SMALL_TABLE].concat();
    assert_eq!(
        resolved(&part).unwrap(),
        resolved(&[b"\r\n  ", SMALL_TABLE].concat()).unwrap()
    );
}

#[test]
fn a_byte_order_mark_does_not_shift_a_large_indexed_table() {
    let mut part = String::from(r#"<?xml version="1.0"?><sst>"#);
    for i in 0..300_000 {
        part.push_str(&format!("<si><t>s{i}</t></si>"));
    }
    part.push_str("</sst>");
    let plain = resolved(part.as_bytes()).unwrap();
    assert_eq!(plain.len(), 300_000);
    assert_eq!(resolved(&with_bom(part.as_bytes())).unwrap(), plain);
}

#[test]
fn a_byte_order_mark_does_not_shift_rich_phonetic_and_escaped_entries() {
    let part = "<sst><si><r><rPr><b/></rPr><t>a</t></r><r><t xml:space=\"preserve\"> b </t></r></si><si><t>x_x000D_y &amp; &lt;z&gt;</t><rPh sb=\"0\" eb=\"1\"><t>ph</t></rPh></si><si/><si><t>\u{1F600}</t></si></sst>";
    let plain = resolved(part.as_bytes()).unwrap();
    assert_eq!(plain, ["a b ", "x\ry & <z>", "", "\u{1F600}"]);
    assert_eq!(resolved(&with_bom(part.as_bytes())).unwrap(), plain);
}

#[test]
fn a_byte_order_mark_only_part_is_refused_like_an_empty_one() {
    assert!(resolved(UTF8_BOM).is_err());
    assert!(resolved(b"").is_err());
}

#[test]
fn a_byte_order_mark_inside_the_part_is_left_alone() {
    let part = [b"<sst><si><t>a</t></si>".as_slice(), UTF8_BOM, b"</sst>"].concat();
    assert_eq!(resolved(&part).unwrap(), ["a"]);
}

#[test]
fn a_short_part_that_is_not_a_byte_order_mark_is_kept_whole() {
    assert!(resolved(b"<s").is_err());
    assert!(resolved(b"\xEF\xBB<sst/>").is_err());
    assert_eq!(resolved(b"<sst/>").unwrap(), Vec::<String>::new());
}
