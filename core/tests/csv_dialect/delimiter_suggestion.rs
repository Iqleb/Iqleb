use crate::common;
use common::write_file;
use iqleb_core::{inspect_with, suggested_delimiter, CsvOptions};

#[test]
fn a_semicolon_csv_suggests_its_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "semi.csv",
        "name;qty;city\nZoe;3;Berlin\nAli;5;Paris\n",
    );

    let info = inspect_with(&input, None, &CsvOptions::default()).unwrap();
    assert_eq!(info.columns.len(), 1);
    assert_eq!(
        serde_json::to_value(&info).unwrap()["suggestedDelimiter"],
        ";"
    );
}

#[test]
fn only_a_competing_delimiter_that_recurs_is_suggested() {
    let dir = tempfile::tempdir().unwrap();
    for (name, content, expected) in [
        ("semidec.csv", "name;price\nTea;1,5\nCake;2,25\n", Some(";")),
        ("tabbed.csv", "a\tb\n1\t2\n", Some("\\t")),
        ("commas.tsv", "a,b\n1,2\n", Some(",")),
        ("semi.psv", "a;b\n1;2\n", Some(";")),
        ("more_semicolons.csv", "a,b;c;d\n1,2;3;4\n", None),
        ("plain.csv", "name,qty\nZoe,3\n", None),
        ("single.csv", "value\n1\n2\n", None),
        ("semi.txt", "a;b\n1;2\n", None),
        ("rows.jsonl", "{\"a\":1}\n", None),
    ] {
        let input = write_file(dir.path(), name, content);
        let suggested = suggested_delimiter(&input, &CsvOptions::default()).unwrap();
        assert_eq!(suggested.as_deref(), expected, "{name}");
    }
}

#[test]
fn an_explicit_delimiter_suppresses_the_suggestion() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "semi.csv", "a;b\n1;2\n");
    let csv = CsvOptions {
        delimiter: Some(b';'),
        ..Default::default()
    };

    assert_eq!(suggested_delimiter(&input, &csv).unwrap(), None);
    assert_eq!(
        inspect_with(&input, None, &csv)
            .unwrap()
            .suggested_delimiter,
        None
    );
}

#[test]
fn a_quoted_line_break_does_not_turn_off_the_delimiter_advice() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "multiline.csv",
        "id;note\n1;\"first line\nsecond line\"\n2;plain\n",
    );
    assert_eq!(
        suggested_delimiter(&input, &CsvOptions::default()).unwrap(),
        Some(";".to_string())
    );
}
