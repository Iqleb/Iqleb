use crate::harness::{convert_to, one_column, round_trip, write_seed};
use crate::model::{Cell, ColType, Column, Dataset, Leaf};
use chrono::NaiveDateTime;
use iqleb_core::{convert, ConvertOptions, NoteKind, OutputFormat};
use serde_json::Value;

#[test]
pub(crate) fn xlsx_must_not_drop_trailing_rows_that_write_no_cell() {
    let dir = tempfile::tempdir().expect("tempdir");
    let one_column = |ty: ColType, cells: Vec<Cell>| Dataset {
        columns: vec![Column {
            name: "v".to_string(),
            ty,
            cells,
        }],
    };

    assert_eq!(
        round_trip(
            dir.path(),
            &one_column(ColType::Scalar(Leaf::Int), vec![Cell::Null, Cell::Null]),
            OutputFormat::Xlsx
        )
        .expect("round trip"),
        vec![r#"{"v":null}"#, r#"{"v":null}"#]
    );

    assert_eq!(
        round_trip(
            dir.path(),
            &one_column(ColType::Scalar(Leaf::Str), vec![Cell::Str(String::new())]),
            OutputFormat::Xlsx
        )
        .expect("round trip"),
        vec![r#"{"v":null}"#]
    );

    assert_eq!(
        round_trip(
            dir.path(),
            &one_column(ColType::Scalar(Leaf::Int), vec![Cell::Int(1), Cell::Null]),
            OutputFormat::Xlsx
        )
        .expect("round trip"),
        vec![r#"{"v":1}"#, r#"{"v":null}"#]
    );
}

#[test]
pub(crate) fn xlsx_must_not_retype_a_float_that_no_i64_can_hold() {
    let two_pow_63 = 9_223_372_036_854_775_808.0f64;
    assert_eq!(two_pow_63, i64::MAX as f64);
    assert_eq!(two_pow_63.fract(), 0.0);

    let cells = vec![Cell::Float(two_pow_63), Cell::Float(0.0)];
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Float),
            cells.clone(),
            OutputFormat::Xlsx
        ),
        vec![
            serde_json::json!(9_223_372_036_854_775_808.0f64),
            serde_json::json!(0.0),
        ],
        "a float outside the i64 range must stay a float, as CSV already does"
    );
    assert_eq!(
        one_column(ColType::Scalar(Leaf::Float), cells, OutputFormat::Csv),
        vec![
            serde_json::json!(9_223_372_036_854_775_808.0f64),
            serde_json::json!(0.0),
        ],
    );
}

#[test]
pub(crate) fn xlsx_must_not_truncate_a_timestamp_to_the_millisecond() {
    let us = NaiveDateTime::parse_from_str("2024-01-15T10:30:00.123456", "%Y-%m-%dT%H:%M:%S%.f")
        .expect("a literal timestamp")
        .and_utc()
        .timestamp_micros();
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Timestamp),
            vec![Cell::Timestamp(us)],
            OutputFormat::Xlsx,
        ),
        vec![Value::String("2024-01-15T10:30:00.123456".to_string())],
        "the serial has ~0.63us of resolution here, so the microseconds must survive"
    );
}

#[test]
pub(crate) fn json_array_reader_must_not_shift_a_float_by_one_ulp() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("in.json");
    std::fs::write(&input, "[{\"v\":5.885755164896772e+184}]\n").expect("write input");
    let out = dir.path().join("out.jsonl");
    convert_to(&input, &out, OutputFormat::Jsonl).expect("convert");
    assert_eq!(
        std::fs::read_to_string(&out).expect("read output"),
        "{\"v\":5.885755164896772e+184}\n"
    );
}

#[test]
pub(crate) fn xlsx_far_timestamp_that_reads_as_a_stored_millisecond_is_noted_not_silent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dataset = Dataset {
        columns: vec![Column {
            name: "with\nnewline".to_string(),
            ty: ColType::Scalar(Leaf::Timestamp),
            cells: vec![Cell::Timestamp(195_104_536_999_021_423)],
        }],
    };
    let seed = write_seed(dir.path(), &dataset);
    let out = dir.path().join("out.xlsx");
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        ..Default::default()
    };
    let report = convert(&seed, &out, &options, |_| {}).expect("convert");
    let noted: Vec<_> = report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::TimestampPrecision)
        .map(|d| (d.columns.clone(), d.count))
        .collect();
    assert_eq!(noted, vec![(vec!["with\nnewline".to_string()], Some(1))]);
    assert_eq!(
        crate::harness::read_back_row_texts(&out).expect("read back"),
        vec![r#"{"with\nnewline":"8152-08-13T08:43:19.021"}"#]
    );
}

#[test]
pub(crate) fn xlsx_model_quantizes_a_fifteen_digit_stored_millisecond_to_the_millisecond() {
    let us = 195_104_536_999_021_423;
    assert_eq!(
        crate::xlsx_serial::quantize(us, &[Cell::Timestamp(us)]),
        195_104_536_999_021_000
    );
}

#[test]
pub(crate) fn xlsx_model_quantizes_a_serial_only_fifteen_digit_rounding_reaches() {
    let us = 199_958_056_762_152_414;
    assert_eq!(
        crate::xlsx_serial::quantize(us, &[Cell::Timestamp(us)]),
        199_958_056_762_152_000
    );
}

#[test]
pub(crate) fn ods_refusal_names_the_first_unrepresentable_character_in_row_order() {
    let text_column = |name: &str, cells: Vec<Cell>| Column {
        name: name.to_string(),
        ty: ColType::Scalar(Leaf::Str),
        cells,
    };
    let dataset = Dataset {
        columns: vec![
            text_column(
                "a,b\"c",
                vec![Cell::Null, Cell::Null, Cell::Str("\0".to_string())],
            ),
            text_column(
                "case",
                vec![Cell::Null, Cell::Str("\u{1}".to_string()), Cell::Null],
            ),
        ],
    };
    assert_eq!(
        crate::first_character_xml_cannot_hold(&dataset),
        Some('\u{1}')
    );
    crate::check_ods_refusal(&dataset, '\u{1}').expect("the refusal names U+0001");
}

#[test]
pub(crate) fn delimited_text_whose_nul_cells_look_like_utf16_is_refused_and_never_misread() {
    for (name, texts, encoding) in [
        ("0", &["\0", "\0"][..], "UTF-16BE"),
        ("ab", &["\0", "\0"], "UTF-16LE"),
        ("0", &["\0", "\u{1}", "\u{4}", "\0"], "UTF-16BE"),
        ("ab", &["\0", "\u{1}", "\u{4}", "\0"], "UTF-16LE"),
    ] {
        let dataset = Dataset {
            columns: vec![Column {
                name: name.to_string(),
                ty: ColType::Scalar(Leaf::Str),
                cells: texts
                    .iter()
                    .map(|text| Cell::Str(text.to_string()))
                    .collect(),
            }],
        };
        for to in crate::DELIMITED_TARGETS {
            let dir = tempfile::tempdir().expect("tempdir");
            let refusal = round_trip(dir.path(), &dataset, *to).expect_err("refused");
            let named = format!("the file is in {encoding} with no byte order mark");
            assert!(refusal.contains(&named), "{to} under {name:?}: {refusal}");
            crate::check_round_trip(&dataset, *to, |c, r| crate::flat_grid_cell(c, r, *to))
                .unwrap_or_else(|error| panic!("{to} under {name:?}: {error}"));
        }
    }
}
