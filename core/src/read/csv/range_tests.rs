use arrow::array::RecordBatch;
use arrow::datatypes::{Field, Schema, SchemaRef};
use std::sync::Arc;

use super::super::text_parallel;
use crate::format::InputFormat;
use crate::types::UiType;
use crate::IqlebError;

use super::reader::decode_range;
use super::test_support::{first_column, no_padding, string_schema};

fn range_error(content: &[u8]) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("range.csv");
    std::fs::write(&path, content).unwrap();
    let schema: SchemaRef = Arc::new(Schema::new(vec![
        Field::new("id", UiType::Boolean.arrow_type(), true),
        Field::new("when", UiType::Timestamp.arrow_type(), true),
    ]));
    let range = (0, content.len() as u64, 1000);
    let decoded = decode_range(
        &path,
        InputFormat::Csv,
        (&schema, &no_padding()),
        b',',
        range,
        text_parallel::range_reader(&path, range.0, range.1),
    );
    decoded.into_iter().find_map(Result::err).unwrap()
}

#[test]
fn a_range_decoder_keeps_a_bom_that_starts_its_range() {
    let content = "\u{feff}a,b\n\u{feff}\u{feff}c,d\n\"\u{feff}e\",f\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("range.csv");
    std::fs::write(&path, content).unwrap();
    let decoded = decode_range(
        &path,
        InputFormat::Csv,
        (&string_schema(2), &no_padding()),
        b',',
        (0, content.len() as u64, 0),
        text_parallel::range_reader(&path, 0, content.len() as u64),
    );
    let batches: Vec<RecordBatch> = decoded.into_iter().map(Result::unwrap).collect();
    assert_eq!(
        first_column(batches),
        ["\u{feff}a", "\u{feff}\u{feff}c", "\u{feff}e"]
    );
}

#[test]
fn a_range_decoder_numbers_errors_from_the_records_before_it() {
    for content in [
        "1,2024-01-01T00:00:00\n2\n",
        "\n1,2024-01-01T00:00:00\r\n2\r\n",
    ] {
        let err = range_error(content.as_bytes());
        assert_eq!(err.kind(), "read-failed", "{content:?}: {err}");
        assert!(
            err.to_string()
                .contains("line 1002 has 1 field where 2 expected"),
            "{content:?}: {err}"
        );
    }
}

#[test]
fn a_range_decoder_names_the_file_line_of_an_invalid_utf8_byte() {
    let err = range_error(b"1,2024-01-01T00:00:00\n2,\xff\n");
    assert_eq!(err.kind(), "invalid-data", "{err}");
    assert!(
        err.to_string().contains("invalid byte 0xFF on line 2"),
        "{err}"
    );
}

#[test]
fn a_range_decoder_names_the_line_that_holds_a_value_that_does_not_parse() {
    let cases: [(&[u8], &str); 3] = [
        (
            b"true,2024-01-01T00:00:00\nfalse,soon\n",
            "Column 'when' has a value that doesn't fit: \
             Cannot parse 'soon' as a timestamp at line 1002",
        ),
        (
            b"true,2024-01-01T00:00:00\nfalse,x' for column 0 at line 9\n",
            "Column 'when' has a value that doesn't fit: Cannot parse \
             'x' for column 0 at line 9' as a timestamp at line 1002",
        ),
        (
            b"true,2024-01-01T00:00:00\nsee line 7,2024-01-01T00:00:00\n",
            "Column 'id' has a value that doesn't fit: Parser error: Error while parsing \
             value 'see line 7' as type 'Boolean' for column 0 at line 1002.",
        ),
    ];
    for (content, expected) in cases {
        let err = range_error(content);
        assert_eq!(err.kind(), "value-out-of-range", "{err}");
        assert!(err.to_string().starts_with(expected), "{err}");
    }
}

#[test]
fn a_range_decoder_ignores_arrow_wording_inside_the_value() {
    let spoofs = [
        "x' for column 1 at line 9",
        "x' for column 7 at line 9",
        "x' as type 'Int64' for column 1 at line 9. Row data: '",
    ];
    for spoof in spoofs {
        let content = format!("true,2024-01-01T00:00:00\n\"{spoof}\",2024-01-01T00:00:00\n");
        let err = range_error(content.as_bytes());
        assert_eq!(err.kind(), "value-out-of-range", "{err}");
        let expected = format!(
            "Column 'id' has a value that doesn't fit: Parser error: Error while parsing \
             value '{spoof}' as type 'Boolean' for column 0 at line 1002. Row data: '[{spoof},"
        );
        assert!(err.to_string().starts_with(&expected), "{err}");
    }
}
