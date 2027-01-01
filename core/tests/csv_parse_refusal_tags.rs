use crate::common::error_fields::tag;
use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, convert_to_writer, OutputFormat};
use std::fmt::Write;

#[test]
fn a_late_value_the_column_type_cannot_hold_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("id,n\n");
    for i in 0..10_050 {
        if i == 10_020 {
            writeln!(text, "{i},x").unwrap();
        } else {
            writeln!(text, "{i},{i}.5").unwrap();
        }
    }
    let input = write_file(dir.path(), "late.csv", text);
    let options = options_for(OutputFormat::Jsonl);
    let error = convert_to_writer(&input, &options, std::io::sink(), |_| {}).unwrap_err();
    assert_eq!(error.kind(), "value-out-of-range", "{error}");
    assert!(
        error
            .to_string()
            .contains("Cannot parse 'x' as a number at line 10022"),
        "{error}"
    );
    assert_eq!(tag(&error).as_deref(), Some("csv-parse-refused"), "{error}");
}

#[test]
fn a_ragged_line_in_a_file_with_no_delimiter_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "plain.txt",
        "title\nfirst line\nsecond line\nhello,world\n",
    );
    let options = options_for(OutputFormat::Jsonl);
    let error = convert(&input, &dir.path().join("o.jsonl"), &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "read-failed", "{error}");
    assert!(
        error.to_string().contains("no delimiter (comma, tab"),
        "{error}"
    );
    assert_eq!(tag(&error).as_deref(), Some("csv-parse-refused"), "{error}");
}
