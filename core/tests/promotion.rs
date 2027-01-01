use crate::common;
use crate::common::options::options_for;

use common::{convert_to, inspect, schema_of, write_file};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};

#[test]
fn mixed_int_and_float_promotes_to_float() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "mix.csv", "a,b\n1,1\n2,2.5\n3,3\n");
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(
        schema_of(&info),
        vec![("a".into(), "integer".into()), ("b".into(), "float".into())]
    );
}

#[test]
fn all_null_column_becomes_string() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nulls.csv", "a,empty\n1,\n2,\n3,\n");
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.columns[1].ui_type.to_string(), "string");
    assert_eq!(info.row_count, Some(3));
    assert!(info.sample.iter().all(|row| row[1].is_none()));
}

#[test]
fn integer_overflowing_i64_demotes_column_to_string() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "big.csv",
        "id,big\n1,9223372036854775808\n2,42\n",
    );
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".into(), "integer".into()),
            ("big".into(), "string".into())
        ]
    );
    assert_eq!(info.sample[0][1], Some("9223372036854775808".to_string()));
}

#[test]
fn zero_padded_integers_demote_their_columns_to_string() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "contacts.csv",
        "zip,phone,sku,offset,balance,delta\n\
         02134,0712345678,000042,-007,0,-3\n\
         10001,0798765432,000108,12,-0,10\n",
    );
    assert_eq!(
        schema_of(&inspect(&input)),
        [
            ("zip", "string"),
            ("phone", "string"),
            ("sku", "string"),
            ("offset", "string"),
            ("balance", "integer"),
            ("delta", "integer"),
        ]
        .map(|(name, ui)| (name.to_string(), ui.to_string()))
    );
    let json = std::fs::read_to_string(convert_to(&input, OutputFormat::Json)).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap(),
        serde_json::json!([
            {
                "zip": "02134", "phone": "0712345678", "sku": "000042",
                "offset": "-007", "balance": 0, "delta": -3,
            },
            {
                "zip": "10001", "phone": "0798765432", "sku": "000108",
                "offset": "12", "balance": 0, "delta": 10,
            },
        ])
    );
}

#[test]
fn zero_padded_floats_demote_their_columns_to_string() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "codes.csv",
        "hs,zip,ratio,signed,price\n\
         0101.21,02134,0.5,-0.25,1.50\n\
         8471.30,NaN,-0.25,0e5,NaN\n\
         0901.11,10001,0.75,3.5,2.25\n",
    );
    assert_eq!(
        schema_of(&inspect(&input)),
        [
            ("hs", "string"),
            ("zip", "string"),
            ("ratio", "float"),
            ("signed", "float"),
            ("price", "float"),
        ]
        .map(|(name, ui)| (name.to_string(), ui.to_string()))
    );
    let json = std::fs::read_to_string(convert_to(&input, OutputFormat::Json)).unwrap();
    let rows: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(rows[0]["hs"], "0101.21");
    assert_eq!(rows[0]["zip"], "02134");
    assert_eq!(rows[1]["zip"], "NaN");
    assert_eq!(rows[2]["zip"], "10001");
}

#[test]
fn value_that_does_not_parse_demotes_to_string() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "mixed.csv", "a\n1\ntwo\n3\n");
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.columns[0].ui_type.to_string(), "string");
}

#[test]
fn duplicate_headers_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "dup.csv", "x,y,x\n1,2,3\n");
    let output = dir.path().join("dup.parquet");
    let err = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap_err();
    match &err {
        IqlebError::DuplicateColumn { name, .. } => assert_eq!(name, "x"),
        other => panic!("expected DuplicateColumn, got: {other}"),
    }
    assert_eq!(
        err.to_string(),
        "Column 'x' appears twice — fix the header row and try again."
    );
}

#[test]
fn utf8_bom_is_stripped_from_header() {
    let dir = tempfile::tempdir().unwrap();
    let mut content = vec![0xEF, 0xBB, 0xBF];
    content.extend_from_slice(b"name,age\nAmina,30\n");
    let input = write_file(dir.path(), "bom.csv", content);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.columns[0].name, "name");
    assert_eq!(info.row_count, Some(1));
}

#[test]
fn tsv_and_txt_delimiters() {
    let dir = tempfile::tempdir().unwrap();
    let tsv = write_file(dir.path(), "t.tsv", "a\tb\n1\tx\n");
    let info = inspect(&convert_to(&tsv, OutputFormat::Parquet));
    assert_eq!(info.columns.len(), 2);

    let txt = write_file(dir.path(), "t.txt", "a;b;c\n1;2;3\n");
    let info = inspect(&convert_to(&txt, OutputFormat::Parquet));
    assert_eq!(info.columns.len(), 3);
}

#[test]
fn date_and_timestamp_inference() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "dates.csv",
        "d,ts\n2024-01-15,2024-01-15T10:30:00\n2023-06-01,2023-06-01T00:00:01\n",
    );
    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(info.columns[0].ui_type.to_string(), "date");
    assert_eq!(info.columns[1].ui_type.to_string(), "timestamp");
}

#[test]
fn invalid_row_group_size_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", "a\n1\n");
    let output = dir.path().join("a.parquet");
    let options = ConvertOptions {
        row_group_size: 100,
        ..Default::default()
    };
    let err = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(matches!(
        err,
        IqlebError::InvalidRowGroupSize { given: 100 }
    ));
}

#[test]
fn converting_onto_the_input_is_rejected_and_input_survives() {
    let dir = tempfile::tempdir().unwrap();
    let content = "a;b\n1;x\n2;y\n";
    let input = write_file(dir.path(), "self.txt", content);
    let options = options_for(OutputFormat::Csv);
    let dotted = dir.path().join(".").join("self.txt");
    for output in [input.clone(), dotted] {
        let err = convert(&input, &output, &options, |_| {}).unwrap_err();
        assert!(
            matches!(err, IqlebError::OutputIsInput { .. }),
            "got: {err}"
        );
    }
    assert_eq!(std::fs::read_to_string(&input).unwrap(), content);
}

#[test]
fn converting_to_the_same_format_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", "a\n1\n");
    let output = dir.path().join("out.csv");
    let options = options_for(OutputFormat::Csv);
    let err = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(matches!(err, IqlebError::UnsupportedConversion { .. }));
    assert!(err.to_string().contains("already in that format"));
}

fn jsonl_text(input: &std::path::Path) -> String {
    std::fs::read_to_string(convert_to(input, OutputFormat::Jsonl)).unwrap()
}

#[test]
fn csv_unsafe_integer_beside_a_real_stays_exact() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "mixed.csv",
        "value\n9007199254740993\n0.5\n-9007199254740993\n",
    );

    assert_eq!(
        jsonl_text(&input),
        "{\"value\":\"9007199254740993\"}\n{\"value\":\"0.5\"}\n{\"value\":\"-9007199254740993\"}\n"
    );
    for to in [OutputFormat::Parquet, OutputFormat::Arrow] {
        let info = inspect(&convert_to(&input, to));
        assert_eq!(schema_of(&info), vec![("value".into(), "string".into())]);
        assert_eq!(info.sample[0][0], Some("9007199254740993".to_string()));
    }
}

#[test]
fn csv_unsafe_integer_after_the_sample_is_widened_not_rounded() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("value\n");
    for _ in 0..10_000 {
        text.push_str("0.5\n");
    }
    text.push_str("9007199254740993\n");
    let input = write_file(dir.path(), "late.csv", text);

    let output = dir.path().join("late.jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(&input, &output, &options, |_| {}).unwrap();

    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    let lines: Vec<String> = std::fs::read_to_string(&output)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(lines.len(), 10_001);
    assert_eq!(lines[10_000], "{\"value\":\"9007199254740993\"}");
}

#[test]
fn csv_integers_beyond_two_to_the_53_stay_numeric_unless_a_real_joins_them() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "controls.csv",
        "only_ints,small_mix,edge_mix\n\
         9007199254740993,2,9007199254740992\n\
         -9223372036854775808,0.5,0.5\n",
    );

    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(
        schema_of(&info),
        vec![
            ("only_ints".into(), "integer".into()),
            ("small_mix".into(), "float".into()),
            ("edge_mix".into(), "float".into())
        ]
    );
    assert!(jsonl_text(&input).starts_with("{\"only_ints\":9007199254740993,\"small_mix\":2.0,"));
}
