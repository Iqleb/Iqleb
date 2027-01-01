use crate::common::utf16::utf16;
use crate::input_encoding_edges::support::to_tsv;
use iqleb_core::InputEncoding;

const SPLIT_BYTES: usize = 8 * 1024 * 1024;

fn table(header: &str, row: &str) -> String {
    let mut text = format!("{header}\n");
    let mut units = text.encode_utf16().count();
    let row_units = row.encode_utf16().count() + 1;
    while units * 2 <= SPLIT_BYTES {
        text.push_str(row);
        text.push('\n');
        units += row_units;
    }
    text
}

fn assert_same_cells(text: &str) {
    let expected = text.replace(',', "\t");
    for encoding in [InputEncoding::Utf16Le, InputEncoding::Utf16Be] {
        let bytes = utf16(text, false, matches!(encoding, InputEncoding::Utf16Le));
        assert!(bytes.len() > SPLIT_BYTES);
        let converted = to_tsv("in.csv", &bytes, Some(encoding)).unwrap();
        assert!(
            converted == expected,
            "{encoding:?}: {:?}",
            converted.get(..60)
        );
    }
}

#[test]
fn a_large_declared_utf16_file_with_a_header_like_ascii_is_decoded() {
    assert_same_cells(&table(
        "\u{7c7b}\u{522b}",
        "\u{7c7b}\u{522b} one two three four five six seven eight",
    ));
}

#[test]
fn a_large_declared_utf16_file_with_two_columns_and_such_a_header_is_decoded() {
    assert_same_cells(&table(
        "\u{7c7b}\u{522b},name",
        "\u{7c7b}\u{522b},one two three four five six seven eight",
    ));
}
