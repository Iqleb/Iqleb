use iqleb_core::{convert, ConvertOptions, OutputFormat};
use serde_json::{Number, Value};

use crate::harness::{convert_to, one_column, read_back_row_texts, round_trip, write_seed};
use crate::model::{Cell, ColType, Column, Dataset, Leaf};

#[test]
pub(crate) fn delimited_text_and_xlsx_write_a_nested_column_as_one_json_text_cell() {
    let ty = ColType::Struct(vec![
        ("n".to_string(), Leaf::Int),
        ("w".to_string(), Leaf::Str),
    ]);
    let cells = vec![
        Cell::Struct(vec![Cell::Int(1), Cell::Str("x".to_string())]),
        Cell::Null,
        Cell::Struct(vec![Cell::Null, Cell::Str(String::new())]),
    ];
    for to in [
        OutputFormat::Csv,
        OutputFormat::Tsv,
        OutputFormat::Psv,
        OutputFormat::Xlsx,
    ] {
        assert_eq!(
            one_column(ty.clone(), cells.clone(), to),
            vec![
                Value::String(r#"{"n":1,"w":"x"}"#.to_string()),
                Value::Null,
                Value::String(r#"{"n":null,"w":""}"#.to_string()),
            ],
            "{to} should flatten the struct to JSON text"
        );
    }
    assert_eq!(
        one_column(ty, cells, OutputFormat::Parquet)[0],
        serde_json::json!({"n": 1, "w": "x"})
    );
}

#[test]
pub(crate) fn delimited_text_cannot_tell_an_empty_string_from_a_null() {
    for to in [OutputFormat::Csv, OutputFormat::Tsv, OutputFormat::Psv] {
        assert_eq!(
            one_column(
                ColType::Scalar(Leaf::Str),
                vec![
                    Cell::Str(String::new()),
                    Cell::Null,
                    Cell::Str("kept".to_string()),
                ],
                to,
            ),
            vec![Value::Null, Value::Null, Value::String("kept".to_string())],
            "{to}"
        );
    }
}

#[test]
pub(crate) fn delimited_text_retypes_a_column_whose_text_all_looks_numeric() {
    for to in [OutputFormat::Csv, OutputFormat::Tsv, OutputFormat::Psv] {
        assert_eq!(
            one_column(
                ColType::Scalar(Leaf::Str),
                vec![Cell::Str("42".to_string()), Cell::Str("7".to_string())],
                to,
            ),
            vec![serde_json::json!(42), serde_json::json!(7)],
            "{to}"
        );
        assert_eq!(
            one_column(
                ColType::Scalar(Leaf::Str),
                vec![Cell::Str("0042".to_string()), Cell::Str("x".to_string())],
                to,
            ),
            vec![
                Value::String("0042".to_string()),
                Value::String("x".to_string())
            ],
            "{to}"
        );
    }
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Str),
            vec![Cell::Str("0042".to_string()), Cell::Str("7".to_string())],
            OutputFormat::Xlsx,
        ),
        vec![
            Value::String("0042".to_string()),
            Value::String("7".to_string())
        ]
    );
}

#[test]
pub(crate) fn flat_grids_carry_every_control_character() {
    for cp in (0u32..0x20).chain(std::iter::once(0x7f)) {
        let ch = char::from_u32(cp).expect("a control code point is a char");
        let text = format!("a{ch}b");
        for to in [
            OutputFormat::Csv,
            OutputFormat::Tsv,
            OutputFormat::Psv,
            OutputFormat::Xlsx,
        ] {
            assert_eq!(
                one_column(
                    ColType::Scalar(Leaf::Str),
                    vec![Cell::Str(text.clone()), Cell::Str("z".to_string())],
                    to,
                ),
                vec![Value::String(text.clone()), Value::String("z".to_string())],
                "{to} lost or altered U+{cp:04X}"
            );
        }
    }
}

#[test]
pub(crate) fn xlsx_carries_noncharacters_fffe_and_ffff() {
    for ch in ['\u{FFFE}', '\u{FFFF}'] {
        let text = format!("a{ch}b");
        assert_eq!(
            one_column(
                ColType::Scalar(Leaf::Str),
                vec![Cell::Str(text.clone()), Cell::Str("z".to_string())],
                OutputFormat::Xlsx,
            ),
            vec![Value::String(text), Value::String("z".to_string())],
            "xlsx lost or altered U+{:04X}",
            ch as u32
        );
    }
}

#[test]
pub(crate) fn nan_and_infinity_render_as_text() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dataset = Dataset {
        columns: vec![Column {
            name: "v".to_string(),
            ty: ColType::Scalar(Leaf::Float),
            cells: vec![
                Cell::Float(f64::NAN),
                Cell::Float(f64::INFINITY),
                Cell::Float(f64::NEG_INFINITY),
                Cell::Float(1.5),
            ],
        }],
    };
    let seed = write_seed(dir.path(), &dataset);
    let out = dir.path().join("out.jsonl");
    convert_to(&seed, &out, OutputFormat::Jsonl).expect("convert");
    assert_eq!(
        std::fs::read_to_string(&out).expect("read output"),
        "{\"v\":\"NaN\"}\n{\"v\":\"inf\"}\n{\"v\":\"-inf\"}\n{\"v\":1.5}\n"
    );
    assert_eq!(
        read_back_row_texts(&out).expect("read back"),
        vec![
            r#"{"v":"NaN"}"#,
            r#"{"v":"inf"}"#,
            r#"{"v":"-inf"}"#,
            r#"{"v":"1.5"}"#,
        ]
    );
}

#[test]
pub(crate) fn parquet_and_jsonl_keep_full_float_precision() {
    let awkward = [
        5.885755164896772e184,
        -1.6520865842973491e181,
        0.1 + 0.2,
        5e-324,
        1e300,
        f64::MAX,
        f64::MIN_POSITIVE,
        -0.0,
    ];
    let dir = tempfile::tempdir().expect("tempdir");
    let dataset = Dataset {
        columns: vec![Column {
            name: "v".to_string(),
            ty: ColType::Scalar(Leaf::Float),
            cells: awkward.iter().copied().map(Cell::Float).collect(),
        }],
    };
    let expected: Vec<String> = awkward
        .iter()
        .map(|f| format!("{{\"v\":{}}}", Number::from_f64(*f).expect("finite")))
        .collect();
    for to in [OutputFormat::Parquet, OutputFormat::Jsonl] {
        assert_eq!(
            round_trip(dir.path(), &dataset, to).expect("round trip"),
            expected,
            "{to} must not change a float"
        );
    }
}

#[test]
pub(crate) fn duplicate_column_names_are_rejected_not_round_tripped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("dupes.csv");
    std::fs::write(&input, "a,a\n1,2\n").expect("write input");
    let err = convert(
        &input,
        &dir.path().join("out.parquet"),
        &ConvertOptions::default(),
        |_| {},
    )
    .expect_err("a duplicate column should be rejected");
    assert!(
        matches!(err, iqleb_core::IqlebError::DuplicateColumn { .. }),
        "expected a duplicate-column error, got {err}"
    );
}
