use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

const WHOLE: &str = "<rows><row><a>x</a></row></rows>";

fn assert_refused(bytes: &[u8]) {
    refused("case.xml", bytes, OutputFormat::Csv);
}

fn settles(bytes: &[u8]) {
    run("case.xml", bytes, OutputFormat::Csv);
}

fn rows(bytes: &[u8]) -> u64 {
    let outcome = run("case.xml", bytes, OutputFormat::Csv);
    outcome.inspected.unwrap();
    outcome.converted.unwrap().rows
}

#[test]
fn a_whole_document_converts_its_records() {
    assert_eq!(rows(WHOLE.as_bytes()), 1);
    let mut marked = vec![0xEF, 0xBB, 0xBF];
    marked.extend_from_slice(WHOLE.as_bytes());
    assert_eq!(rows(&marked), 1);
    for ending in ["\n", "\r\n", "\r"] {
        assert_eq!(
            rows(WHOLE.replace("><", &format!(">{ending}<")).as_bytes()),
            1
        );
    }
}

#[test]
fn every_truncation_is_refused() {
    for length in 0..WHOLE.len() {
        assert_refused(&WHOLE.as_bytes()[..length]);
    }
}

#[test]
fn foreign_and_blank_content_is_refused() {
    let hostile: [&[u8]; 6] = [
        b"x",
        b" \r\n\t ",
        b"a,b\n1,2\n",
        b"PK\x03\x04\x14\x00\x00\x00",
        &[0xFF; 64],
        &[0x00; 64],
    ];
    for bytes in hostile {
        assert_refused(bytes);
    }
}

#[test]
fn damaged_encodings_return_a_clean_result() {
    for order in [u16::to_le_bytes, u16::to_be_bytes] {
        let mark = order(0xFEFF);
        let mut bytes = mark.to_vec();
        bytes.extend(WHOLE.encode_utf16().flat_map(order));
        settles(&bytes);
        bytes.pop();
        assert_refused(&bytes);
    }
    let mut broken = WHOLE.as_bytes().to_vec();
    broken[WHOLE.find(">x<").unwrap() + 1] = 0xFF;
    assert_refused(&broken);
    assert_refused(format!("<?xml version=\"1.0\" encoding=\"nonsense\"?>{WHOLE}").as_bytes());
}

#[test]
fn entity_declarations_and_bad_references_are_refused() {
    let declared = format!(
        "<!DOCTYPE d [<!ENTITY a \"b\">]>{}",
        WHOLE.replace(">x<", ">&a;<")
    );
    assert_refused(declared.as_bytes());
    for reference in ["&a;", "&#x110000;", "&#99999999999;", "&"] {
        assert_refused(WHOLE.replace(">x<", &format!(">{reference}<")).as_bytes());
    }
}

#[test]
fn deeply_nested_elements_are_refused() {
    let nested = format!("{}{}", "<b>".repeat(100_000), "</b>".repeat(100_000));
    assert_refused(WHOLE.replace(">x<", &format!(">{nested}<")).as_bytes());
}

#[test]
fn damaged_structure_is_refused() {
    for text in [
        "<rows><row></rows></row>",
        "<rows></rows><rows></rows>",
        "</rows>",
        "<rows><row a=\"1\" a=\"2\"/></rows>",
        "<rows><row a=1/></rows>",
    ] {
        assert_refused(text.as_bytes());
    }
}

#[test]
fn repeated_fields_and_very_long_text_return_a_clean_result() {
    settles(
        WHOLE
            .replace("<a>x</a>", &"<a>x</a>".repeat(5000))
            .as_bytes(),
    );
    let long = "a".repeat(1 << 16);
    assert_eq!(
        rows(WHOLE.replace(">x<", &format!(">{long}<")).as_bytes()),
        1
    );
}
