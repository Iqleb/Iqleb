use super::support::*;
use crate::common::utf16::utf16;
use crate::docx_import_support::{body_document, paragraph_texts, DOCUMENT};
use iqleb_core::rich_content::read_docx;

fn utf16_package(big_endian: bool) -> Vec<(String, Vec<u8>)> {
    let mut entries = package_entries("word/document.xml", DOCUMENT, None);
    for (name, bytes) in &mut entries {
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let text = String::from_utf8(bytes.clone()).expect("UTF-8 entry");
            *bytes = utf16(
                &text.replace(r#"encoding="UTF-8""#, r#"encoding="UTF-16""#),
                true,
                !big_endian,
            );
        }
    }
    entries
}

#[test]
fn utf16_xml_parts_import_in_either_byte_order() {
    let baseline = baseline_document();
    for big_endian in [false, true] {
        let (_temp, path) = write_entries(&utf16_package(big_endian));
        let report = read_docx(&path).unwrap_or_else(|error| panic!("{big_endian}: {error}"));
        assert_eq!(report.document, baseline, "big endian {big_endian}");
    }
}

#[test]
fn a_renamed_utf16_main_part_imports() {
    let document = body_document("<w:p><w:r><w:t>utf-16 part</w:t></w:r></w:p>");
    let mut entries = package_entries("word/main.xml", &document, None);
    entries
        .iter_mut()
        .filter(|entry| entry.0 == "word/main.xml")
        .for_each(|entry| entry.1 = utf16(&document, true, true));
    let (_temp, path) = write_entries(&entries);
    let texts = paragraph_texts(&read_docx(&path).expect("UTF-16 renamed main part").document);
    assert_eq!(texts, ["utf-16 part"]);
}

#[test]
fn malformed_utf16_parts_are_refused_naming_utf16() {
    let document = body_document("<w:p><w:r><w:t>text</w:t></w:r></w:p>");
    let (head, tail) = document.split_once("<w:t>").expect("text element");
    let with_units = |units: &[u16]| {
        let mut bytes = vec![0xFF, 0xFE];
        let text = format!("{head}<w:t>");
        for unit in text
            .encode_utf16()
            .chain(units.iter().copied())
            .chain(tail.encode_utf16())
        {
            bytes.extend(unit.to_le_bytes());
        }
        bytes
    };
    let mut odd = utf16(&document, true, true);
    odd.push(0x41);
    let mut no_bom = utf16(&document, true, true);
    no_bom.drain(..2);
    let cases = [
        ("odd length", odd),
        ("lone high surrogate", with_units(&[0xD800])),
        ("lone low surrogate", with_units(&[0xDC00])),
        ("high surrogate then text", with_units(&[0xD800, 0x41])),
        ("no byte-order mark", no_bom),
    ];
    for (name, bytes) in cases {
        let mut entries = package_entries("word/document.xml", DOCUMENT, None);
        entries
            .iter_mut()
            .filter(|entry| entry.0 == "word/document.xml")
            .for_each(|entry| entry.1 = bytes.clone());
        let (_temp, path) = write_entries(&entries);
        let error = read_docx(&path).expect_err(name);
        assert_eq!(error.kind(), "malformed", "{name}: {error}");
        assert!(error.to_string().contains("UTF-16"), "{name}: {error}");
    }
}
