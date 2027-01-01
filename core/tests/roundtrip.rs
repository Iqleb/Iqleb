use crate::common::options::options_for;
use arrow::array::{Decimal128Array, Int32Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use iqleb_core::OutputFormat;
use serde_json::Value;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::common;
use common::{convert_to, inspect};

fn corpus_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/test_datasets/sample")
}

fn read_jsonl_cells(path: &Path, column: &str) -> Vec<Option<String>> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let row: Value = serde_json::from_str(line).expect("valid jsonl row");
            match row.get(column) {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(other) => Some(other.to_string()),
            }
        })
        .collect()
}

fn read_csv_cells(path: &Path, column: &str) -> Vec<Option<String>> {
    let text = fs::read_to_string(path).expect("read csv");
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().expect("csv header").split(',').collect();
    let at = header
        .iter()
        .position(|h| h.trim_matches('"') == column)
        .unwrap_or_else(|| panic!("{column} missing in csv header"));
    lines
        .map(|line| {
            let row: Vec<&str> = line.split(',').collect();
            let cell = row[at].trim_matches('"');
            (!cell.is_empty()).then(|| cell.to_string())
        })
        .collect()
}

#[test]
fn parquet_to_arrow_ipc_to_text_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let source = corpus_root().join("parquet/financials_sample.parquet");
    let work = dir.path().join("financials.parquet");
    fs::copy(&source, &work).unwrap();

    let arrow_file = convert_to(&work, OutputFormat::Arrow);
    let jsonl_file = convert_to(&arrow_file, OutputFormat::Jsonl);
    let csv_file = convert_to(&arrow_file, OutputFormat::Csv);
    let tsv_file = convert_to(&arrow_file, OutputFormat::Tsv);

    let baseline_jsonl = corpus_root().join("jsonl/financials_sample.jsonl");

    for column in ["amount", "unit_price", "tax_rate", "adjustment"] {
        let expected = read_jsonl_cells(&baseline_jsonl, column);
        let actual_jsonl = read_jsonl_cells(&jsonl_file, column);
        let actual_csv = read_csv_cells(&csv_file, column);

        assert_eq!(
            actual_jsonl, expected,
            "{column} mismatch in arrow -> jsonl"
        );
        assert_eq!(actual_csv, expected, "{column} mismatch in arrow -> csv");

        let text = fs::read_to_string(&tsv_file).expect("read tsv");
        let mut lines = text.lines();
        let header: Vec<&str> = lines.next().expect("tsv header").split('\t').collect();
        let at = header
            .iter()
            .position(|h| h.trim_matches('"') == column)
            .unwrap();
        let actual_tsv: Vec<Option<String>> = lines
            .map(|l| {
                let cell = l.split('\t').nth(at).unwrap().trim_matches('"');
                (!cell.is_empty()).then(|| cell.to_string())
            })
            .collect();
        assert_eq!(actual_tsv, expected, "{column} mismatch in arrow -> tsv");
    }
}

#[test]
fn parquet_to_arrow_ipc_to_parquet_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let source = corpus_root().join("parquet/financials_sample.parquet");
    let work = dir.path().join("financials.parquet");
    fs::copy(&source, &work).unwrap();

    let arrow_file = convert_to(&work, OutputFormat::Arrow);
    let roundtrip_parquet = dir.path().join("financials_roundtrip.parquet");
    let options = options_for(OutputFormat::Parquet);
    iqleb_core::convert(&arrow_file, &roundtrip_parquet, &options, |_| {})
        .expect("arrow -> parquet conversion failed");

    let final_jsonl = convert_to(&roundtrip_parquet, OutputFormat::Jsonl);
    let baseline_jsonl = corpus_root().join("jsonl/financials_sample.jsonl");

    for column in ["amount", "unit_price", "tax_rate", "adjustment"] {
        let expected = read_jsonl_cells(&baseline_jsonl, column);
        let actual = read_jsonl_cells(&final_jsonl, column);
        assert_eq!(
            actual, expected,
            "{column} mismatch after parquet -> arrow -> parquet -> jsonl"
        );
    }
}

#[test]
fn native_decimal128_arrow_ipc_roundtrip_all_formats() {
    let dir = tempfile::tempdir().unwrap();
    let ipc_path = dir.path().join("native_decimals.arrow");

    let id_array = Arc::new(Int32Array::from(vec![1, 2, 3, 4]));
    let currency_array = Arc::new(
        Decimal128Array::from(vec![Some(125050), Some(-45000), None, Some(75)])
            .with_precision_and_scale(18, 2)
            .expect("valid currency decimal"),
    );
    let rate_array = Arc::new(
        Decimal128Array::from(vec![Some(2000), Some(525), Some(0), None])
            .with_precision_and_scale(5, 4)
            .expect("valid rate decimal"),
    );
    let micro_array = Arc::new(
        Decimal128Array::from(vec![
            Some(12345678901234567890123456789012345678_i128),
            Some(-1000000),
            Some(250000),
            None,
        ])
        .with_precision_and_scale(38, 6)
        .expect("valid micro decimal"),
    );

    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int32, false),
        Field::new("currency", DataType::Decimal128(18, 2), true),
        Field::new("rate", DataType::Decimal128(5, 4), true),
        Field::new("micro", DataType::Decimal128(38, 6), true),
    ]));

    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![id_array, currency_array, rate_array, micro_array],
    )
    .expect("valid record batch");

    let file = File::create(&ipc_path).expect("create arrow ipc file");
    let mut writer = FileWriter::try_new(file, &schema).expect("create arrow file writer");
    writer.write(&batch).expect("write batch");
    writer.finish().expect("finish arrow file");

    let info = inspect(&ipc_path);
    for col in &["currency", "rate", "micro"] {
        let field = info.columns.iter().find(|c| c.name == *col).unwrap();
        assert_eq!(field.ui_type.to_string(), "string");
    }

    let jsonl_out = convert_to(&ipc_path, OutputFormat::Jsonl);
    let expected_currency = vec![
        Some("1250.50".to_string()),
        Some("-450.00".to_string()),
        None,
        Some("0.75".to_string()),
    ];
    let expected_rate = vec![
        Some("0.2000".to_string()),
        Some("0.0525".to_string()),
        Some("0.0000".to_string()),
        None,
    ];
    let expected_micro = vec![
        Some("12345678901234567890123456789012.345678".to_string()),
        Some("-1.000000".to_string()),
        Some("0.250000".to_string()),
        None,
    ];

    assert_eq!(read_jsonl_cells(&jsonl_out, "currency"), expected_currency);
    assert_eq!(read_jsonl_cells(&jsonl_out, "rate"), expected_rate);
    assert_eq!(read_jsonl_cells(&jsonl_out, "micro"), expected_micro);

    let csv_out = convert_to(&ipc_path, OutputFormat::Csv);
    assert_eq!(read_csv_cells(&csv_out, "currency"), expected_currency);
    assert_eq!(read_csv_cells(&csv_out, "rate"), expected_rate);
    assert_eq!(read_csv_cells(&csv_out, "micro"), expected_micro);

    let parquet_out = convert_to(&ipc_path, OutputFormat::Parquet);
    let parquet_jsonl = convert_to(&parquet_out, OutputFormat::Jsonl);
    assert_eq!(
        read_jsonl_cells(&parquet_jsonl, "currency"),
        expected_currency
    );
    assert_eq!(read_jsonl_cells(&parquet_jsonl, "rate"), expected_rate);
    assert_eq!(read_jsonl_cells(&parquet_jsonl, "micro"), expected_micro);
}

#[test]
fn whitespace_only_text_survives_a_jsonl_to_xlsx_to_jsonl_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let rows = [
        r#"{"id":1,"flag":" ","note":"a"}"#,
        r#"{"id":2,"flag":"Y","note":"\t"}"#,
        r#"{"id":3,"flag":"  ","note":" b "}"#,
    ];
    let source = common::write_file(dir.path(), "spaces.jsonl", rows.join("\n"));
    let xlsx = convert_to(&source, OutputFormat::Xlsx);
    let back = dir.path().join("roundtrip.jsonl");
    let options = options_for(OutputFormat::Jsonl);
    iqleb_core::convert(&xlsx, &back, &options, |_| {}).expect("xlsx -> jsonl conversion failed");

    assert_eq!(
        fs::read_to_string(&back)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        rows
    );
}
