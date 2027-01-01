use crate::common;
use crate::common::options::options_for;

use common::{inspect, schema_of, write_file};
use iqleb_core::{
    allowed_outputs, convert, Codec, ConvertOptions, InputFormat, IqlebError, OutputFormat,
};
use std::path::Path;

fn convert_as(input: &Path, to: OutputFormat) -> std::path::PathBuf {
    let output = input.with_file_name(format!("out_{}.{}", to.extension(), to.extension()));
    let options = options_for(to);
    convert(input, &output, &options, |_| {}).expect("conversion should succeed");
    output
}

const CSV: &str = "id,name,score,when\n1,Amina,87.5,2024-01-15\n2,Omar,63.25,2023-06-01\n";

#[test]
fn every_format_pair_is_reachable() {
    let all = [
        OutputFormat::Parquet,
        OutputFormat::Csv,
        OutputFormat::Tsv,
        OutputFormat::Psv,
        OutputFormat::Json,
        OutputFormat::Jsonl,
        OutputFormat::Xlsx,
    ];
    for (input, excluded) in [
        (InputFormat::Csv, Some(OutputFormat::Csv)),
        (InputFormat::Tsv, Some(OutputFormat::Tsv)),
        (InputFormat::Psv, Some(OutputFormat::Psv)),
        (InputFormat::Txt, None),
        (InputFormat::Json, Some(OutputFormat::Json)),
        (InputFormat::Jsonl, Some(OutputFormat::Jsonl)),
        (InputFormat::Xlsx, Some(OutputFormat::Xlsx)),
        (InputFormat::Xls, None),
        (InputFormat::Parquet, None),
    ] {
        let outputs = allowed_outputs(input);
        for format in all {
            if Some(format) == excluded {
                assert!(
                    !outputs.contains(&format),
                    "{input} must not offer {format}"
                );
            } else {
                assert!(outputs.contains(&format), "{input} must offer {format}");
            }
        }
    }
}

#[test]
fn parquet_recompresses_to_parquet_preserving_data() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", CSV);
    let snappy = convert_as(&input, OutputFormat::Parquet);
    let before = inspect(&snappy);

    let recompressed = snappy.with_file_name("recompressed.parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        codec: Codec::Zstd { level: 7 },
        row_group_size: 1_024,
        ..Default::default()
    };
    convert(&snappy, &recompressed, &options, |_| {}).expect("recompression should succeed");

    let after = inspect(&recompressed);
    assert_eq!(after.row_count, before.row_count);
    assert_eq!(schema_of(&after), schema_of(&before));
    assert_eq!(after.sample, before.sample);
}

#[test]
fn parquet_to_parquet_onto_its_own_path_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", CSV);
    let parquet = convert_as(&input, OutputFormat::Parquet);
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        codec: Codec::Zstd { level: 3 },
        ..Default::default()
    };
    let err = convert(&parquet, &parquet, &options, |_| {}).unwrap_err();
    assert!(matches!(err, IqlebError::OutputIsInput { .. }));
}

#[test]
fn txt_converts_directly_to_csv() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.txt", "a;b\n1;x\n2;y\n");
    let csv = convert_as(&input, OutputFormat::Csv);
    let text = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(text, "a,b\n1,x\n2,y\n");
}

#[test]
fn csv_converts_directly_to_xlsx_and_back_reads_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", CSV);
    let xlsx = convert_as(&input, OutputFormat::Xlsx);
    let info = inspect(&xlsx);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.columns[3].ui_type.to_string(), "date");
    assert_eq!(info.sample[0][1], Some("Amina".to_string()));
}

#[test]
fn xlsx_converts_directly_to_json() {
    let dir = tempfile::tempdir().unwrap();
    let csv_input = write_file(dir.path(), "data.csv", CSV);
    let xlsx = convert_as(&csv_input, OutputFormat::Xlsx);

    let json = convert_as(&xlsx, OutputFormat::Json);
    let text = std::fs::read_to_string(&json).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    let rows = parsed.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["id"], serde_json::json!(1));
    assert_eq!(rows[0]["score"], serde_json::json!(87.5));
    assert_eq!(rows[0]["when"], serde_json::json!("2024-01-15"));
}

#[test]
fn json_converts_directly_to_csv() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "data.json",
        r#"[{"id": 1, "name": "Amina"}, {"id": 2, "name": null}]"#,
    );
    let csv = convert_as(&input, OutputFormat::Csv);
    let text = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(text, "id,name\n1,Amina\n2,\n");
}

#[test]
fn jsonl_converts_directly_to_json_and_json_to_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.jsonl", "{\"a\": 1}\n{\"a\": 2}\n");
    let json = convert_as(&input, OutputFormat::Json);
    let parsed: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
    assert_eq!(parsed, serde_json::json!([{"a": 1}, {"a": 2}]));

    let jsonl = convert_as(&json, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(&jsonl).unwrap();
    assert_eq!(text, "{\"a\":1}\n{\"a\":2}\n");
}

#[test]
fn tsv_converts_directly_to_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.tsv", "x\ty\n1\ttrue\n");
    let jsonl = convert_as(&input, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(&jsonl).unwrap();
    assert_eq!(text, "{\"x\":1,\"y\":true}\n");
}

#[test]
fn parquet_with_explicit_zstd_level_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", CSV);
    let output = dir.path().join("out.parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        codec: "zstd:3".parse::<Codec>().unwrap(),
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).expect("conversion should succeed");

    let info = inspect(&output);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.sample[0][1], Some("Amina".to_string()));
}

#[test]
fn out_of_range_zstd_level_is_rejected_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", CSV);
    let output = dir.path().join("out.parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        codec: Codec::Zstd { level: 40 },
        ..Default::default()
    };
    let err = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(matches!(err, IqlebError::InvalidZstdLevel { .. }));
    assert!(!output.exists(), "no partial output should be written");
}
