use serde_json::{json, Value};

use super::detected_encoding_tests::opened;

fn reading(name: &str, contents: &[u8], dialect: Value) -> Value {
    opened(name, contents, dialect).expect("inspect")
}

fn text_reading_of(name: &str, contents: &[u8], dialect: Value) -> Value {
    reading(name, contents, dialect)["textReading"].clone()
}

#[test]
fn a_semicolon_csv_names_the_semicolon_as_detected_and_reads_its_columns() {
    let value = reading("prices.csv", b"name;price\nTea;3\nCake;5\n", json!({}));

    assert_eq!(value["columns"].as_array().unwrap().len(), 2);
    assert_eq!(
        value["textReading"],
        json!({
            "delimiter": ";",
            "delimiterSource": "detected",
            "encoding": "UTF-8",
            "encodingSource": "default",
        })
    );
}

#[test]
fn a_plain_comma_csv_reads_with_the_default_delimiter_and_encoding() {
    let value = text_reading_of("plain.csv", b"a,b\n1,2\n", json!({}));

    assert_eq!(value["delimiter"], ",");
    assert_eq!(value["delimiterSource"], "default");
    assert_eq!(value["encodingSource"], "default");
}

#[test]
fn a_tsv_and_a_psv_read_with_their_extension_default() {
    let tsv = text_reading_of("plain.tsv", b"a\tb\n1\t2\n", json!({}));
    let psv = text_reading_of("plain.psv", b"a|b\n1|2\n", json!({}));

    assert_eq!(tsv["delimiter"], "\\t");
    assert_eq!(tsv["delimiterSource"], "default");
    assert_eq!(psv["delimiter"], "|");
    assert_eq!(psv["delimiterSource"], "default");
}

#[test]
fn a_sep_directive_is_named_as_declared_by_the_file() {
    let value = text_reading_of("piped.csv", b"sep=|\na|b\n1|2\n", json!({}));

    assert_eq!(value["delimiter"], "|");
    assert_eq!(value["delimiterSource"], "declared");
}

#[test]
fn a_sep_directive_that_repeats_the_extension_default_is_still_declared() {
    let value = text_reading_of("commas.csv", b"sep=,\na,b\n1,2\n", json!({}));

    assert_eq!(value["delimiter"], ",");
    assert_eq!(value["delimiterSource"], "declared");
}

#[test]
fn a_delimiter_typed_in_text_options_is_named_as_chosen() {
    let value = text_reading_of(
        "prices.csv",
        b"name;price\nTea;3\n",
        json!({ "delimiter": "\\t" }),
    );

    assert_eq!(value["delimiter"], "\\t");
    assert_eq!(value["delimiterSource"], "chosen");
}

#[test]
fn a_tab_separated_txt_names_the_tab_as_detected() {
    let value = text_reading_of("table.txt", b"a\tb\tc\n1\t2\t3\n4\t5\t6\n", json!({}));

    assert_eq!(value["delimiter"], "\\t");
    assert_eq!(value["delimiterSource"], "detected");
}

#[test]
fn a_fixed_width_layout_reads_with_no_delimiter() {
    for name in ["widths.txt", "widths.fwf", "widths.dat"] {
        let value = text_reading_of(name, b"ab12\ncd34\n", json!({ "fixedWidths": "2,2" }));

        assert_eq!(value["delimiter"], Value::Null, "{name}");
        assert_eq!(value["encoding"], "UTF-8", "{name}");
    }
}

#[test]
fn a_utf16_byte_order_mark_is_named_as_declared_by_the_file() {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend("a,b\n1,2\n".encode_utf16().flat_map(u16::to_le_bytes));

    let value = text_reading_of("wide.csv", &bytes, json!({}));

    assert_eq!(value["encoding"], "UTF-16LE");
    assert_eq!(value["encodingSource"], "declared");
}

#[test]
fn a_file_that_is_not_delimited_text_has_no_text_reading() {
    let value = reading("rows.json", br#"[{"a": 1}]"#, json!({}));

    assert_eq!(value["textReading"], Value::Null);
}

#[test]
fn a_fixed_width_file_keeps_its_own_format_once_its_layout_is_entered() {
    let format = |name: &str| {
        reading(name, b"101Ada \n102Omar\n", json!({ "fixedWidths": "3,4" }))["format"].clone()
    };

    assert_eq!(format("ages.fwf"), "fwf");
    assert_eq!(format("ages.dat"), "fwf");
    assert_eq!(format("ages.txt"), "txt");
}
