use crate::common::options::options_for;
use crate::common::write_file;
use apache_avro::types::Value;
use apache_avro::{Schema, Writer};
use iqleb_core::{convert, inspect_with, CsvOptions, OutputFormat};
use std::path::Path;

const FORMATS: [(&str, &str, &str); 4] = [
    ("parquet", "Parquet", "a Parquet file"),
    ("arrow", "Arrow IPC (Feather)", "an Arrow IPC file"),
    ("orc", "ORC file", "an ORC file"),
    ("avro", "an Avro object container file", "an Avro file"),
];

fn real_file(dir: &Path, extension: &str) -> Vec<u8> {
    match extension {
        "orc" => std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/orc-type-changes/one-stripe.orc"),
        )
        .unwrap(),
        "avro" => {
            let schema = Schema::parse_str(
                r#"{"type":"record","name":"R","fields":[{"name":"id","type":"long"}]}"#,
            )
            .unwrap();
            let mut writer = Writer::new(&schema, Vec::new()).unwrap();
            writer
                .append_value(Value::Record(vec![("id".into(), Value::Long(1))]))
                .unwrap();
            writer.into_inner().unwrap()
        }
        _ => {
            let source = write_file(dir, "source.csv", b"id,name\n1,Amina\n2,Bo\n");
            let real = dir.join(format!("real.{extension}"));
            let to = if extension == "arrow" {
                OutputFormat::Arrow
            } else {
                OutputFormat::Parquet
            };
            let options = options_for(to);
            convert(&source, &real, &options, |_| {}).unwrap();
            std::fs::read(real).unwrap()
        }
    }
}

fn refusals(input: &Path) -> (String, String) {
    let options = options_for(OutputFormat::Jsonl);
    let converted = convert(input, &input.with_extension("out.jsonl"), &options, |_| {})
        .unwrap_err()
        .to_string();
    let inspected = inspect_with(input, None, &CsvOptions::default())
        .unwrap_err()
        .to_string();
    (converted, inspected)
}

#[test]
fn every_ordered_pair_of_columnar_formats_names_the_real_format() {
    let dir = tempfile::tempdir().unwrap();
    for (from, _, kind) in FORMATS {
        let bytes = real_file(dir.path(), from);
        for (under, expected, _) in FORMATS {
            if under == from {
                continue;
            }
            let input = write_file(dir.path(), &format!("x.{under}"), &bytes);
            let message = format!(
                "'{}' isn't valid — expected {expected}: it starts like {kind}; rename it to .{from}",
                input.display()
            );
            let (converted, inspected) = refusals(&input);
            assert_eq!(converted, message, "{from} as .{under}");
            assert_eq!(inspected, message, "{from} as .{under} inspect");
        }
    }
}

#[test]
fn a_damaged_file_with_its_own_signature_keeps_the_parser_message() {
    let dir = tempfile::tempdir().unwrap();
    for (extension, _, _) in FORMATS {
        let bytes = real_file(dir.path(), extension);
        for cut in [bytes.len() / 2, bytes.len() - 3] {
            let input = write_file(dir.path(), &format!("cut.{extension}"), &bytes[..cut]);
            let (converted, inspected) = refusals(&input);
            assert!(
                !converted.contains("starts like"),
                "{extension}: {converted}"
            );
            assert_eq!(inspected, converted, "{extension}");
        }
    }
}

#[test]
fn a_file_with_no_columnar_signature_keeps_the_parser_message() {
    let dir = tempfile::tempdir().unwrap();
    for (extension, _, _) in FORMATS {
        for bytes in [&b"not a columnar file at all"[..], b"", b"PAR1"] {
            let input = write_file(dir.path(), &format!("plain.{extension}"), bytes);
            let (converted, inspected) = refusals(&input);
            assert!(
                !converted.contains("starts like"),
                "{extension}: {converted}"
            );
            assert_eq!(inspected, converted, "{extension}");
        }
    }
}

#[test]
fn an_arrow_head_without_the_arrow_tail_is_not_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"ARROW1\0\0".to_vec();
    bytes.extend([0u8; 200]);
    for extension in ["parquet", "orc", "csv"] {
        let input = write_file(dir.path(), &format!("headless.{extension}"), &bytes);
        let options = options_for(OutputFormat::Jsonl);
        let converted = convert(&input, &input.with_extension("out.jsonl"), &options, |_| {})
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        let inspected = inspect_with(&input, None, &CsvOptions::default())
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        for message in [converted, inspected] {
            assert!(!message.contains("starts like"), "{extension}: {message}");
        }
    }
}
