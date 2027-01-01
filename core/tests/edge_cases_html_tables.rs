use iqleb_core::OutputFormat;

use crate::common::edge_cases::{assert_cut, refused, run};

const WHOLE: &str = "<table><tr><th>a</th></tr><tr><td>x</td></tr></table>";

fn assert_refused(bytes: &[u8]) {
    refused("case.html-tables", bytes, OutputFormat::Csv);
}

fn settles(bytes: &[u8]) {
    run("case.html-tables", bytes, OutputFormat::Csv);
}

fn rows(bytes: &[u8]) -> u64 {
    let outcome = run("case.html-tables", bytes, OutputFormat::Csv);
    outcome.inspected.unwrap();
    outcome.converted.unwrap().rows
}

#[test]
fn a_whole_table_converts_one_row() {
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
fn every_truncation_returns_a_clean_result() {
    for length in 0..WHOLE.len() {
        assert_cut(
            "case.html-tables",
            WHOLE.as_bytes(),
            length,
            OutputFormat::Csv,
        );
    }
}

#[test]
fn content_without_a_table_is_refused() {
    let hostile: [&[u8]; 7] = [
        b"",
        b" \r\n\t ",
        b"plain words\n",
        b"<p>no table</p>",
        b"<table></table>",
        b"PK\x03\x04\x14\x00\x00\x00",
        &[0x00; 64],
    ];
    for bytes in hostile {
        assert_refused(bytes);
    }
}

#[test]
fn damaged_encodings_return_a_clean_result() {
    for order in [u16::to_le_bytes, u16::to_be_bytes] {
        let mut bytes = order(0xFEFF).to_vec();
        bytes.extend(WHOLE.encode_utf16().flat_map(order));
        settles(&bytes);
        bytes.pop();
        settles(&bytes);
    }
    let mut broken = WHOLE.as_bytes().to_vec();
    broken[WHOLE.find(">x<").unwrap() + 1] = 0xFF;
    settles(&broken);
    settles(WHOLE.replace(">x<", ">\0&#0;&#x110000;&nope;<").as_bytes());
}

#[test]
fn impossible_spans_return_a_clean_result() {
    for value in [
        "0",
        "-1",
        "NaN",
        "1000",
        "65535",
        "4294967295",
        "9223372036854775807",
        "99999999999999999999",
    ] {
        for attribute in ["colspan", "rowspan"] {
            let cell = format!("<td {attribute}=\"{value}\">x</td>");
            settles(WHOLE.replace("<td>x</td>", &cell).as_bytes());
        }
    }
}

#[test]
fn deeply_nested_markup_returns_a_clean_result() {
    for tag in ["div", "table", "b"] {
        let nested = format!("<{tag}>").repeat(5000);
        settles(WHOLE.replace(">x<", &format!(">{nested}x<")).as_bytes());
    }
}

#[test]
fn duplicate_headers_and_attributes_return_a_clean_result() {
    settles(
        WHOLE
            .replace("<th>a</th>", &"<th>a</th>".repeat(64))
            .as_bytes(),
    );
    settles(
        WHOLE
            .replace("<td>", "<td a=1 a=2 colspan=2 colspan=3>")
            .as_bytes(),
    );
}
