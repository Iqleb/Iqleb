use crate::common::options::options_for;
use apache_avro::types::Value;
use apache_avro::{Codec, DeflateSettings, Schema, Writer, ZstandardSettings};
use iqleb_core::OutputFormat;
use std::path::Path;

const SCHEMA: &str = r#"{"type":"record","name":"r","fields":[{"name":"id","type":"long"},{"name":"s","type":"string"}]}"#;
const DAMAGED: &str = "expected an Avro object container file: a data block is damaged";
const ENDS_EARLY: &str = "expected an Avro object container file: the file ends early, so it looks incomplete; download or copy it again";

fn avro_bytes(codec: Codec, blocks: usize) -> Vec<u8> {
    let schema = Schema::parse_str(SCHEMA).unwrap();
    let mut writer = Writer::with_codec(&schema, Vec::new(), codec).unwrap();
    for block in 0..blocks {
        for id in 0..100i64 {
            let row = Value::Record(vec![
                ("id".to_string(), Value::Long(id)),
                ("s".to_string(), Value::String(format!("row{block}-{id}"))),
            ]);
            writer.append_value(row).unwrap();
        }
        writer.flush().unwrap();
    }
    writer.into_inner().unwrap()
}

fn rows(path: &Path) -> Result<u64, String> {
    let output = path.with_extension("csv");
    let _ = std::fs::remove_file(&output);
    let options = options_for(OutputFormat::Csv);
    let converted = iqleb_core::convert(path, &output, &options, |_| {});
    let inspected = iqleb_core::inspect(path, None);
    match (converted, inspected) {
        (Ok(_), Ok(info)) => Ok(info.row_count.unwrap_or(0)),
        (Err(a), Err(b)) => {
            assert_eq!(a.to_string(), b.to_string());
            assert!(!output.exists());
            Err(a
                .to_string()
                .replace(&path.display().to_string(), "cut.avro"))
        }
        (a, b) => panic!("convert and inspect disagree: {a:?} / {b:?}"),
    }
}

fn check(codec: Codec) {
    let dir = tempfile::tempdir().unwrap();
    let whole = avro_bytes(codec, 3);
    let first = avro_bytes(codec, 1);
    let two = avro_bytes(codec, 2);
    let header = avro_bytes(codec, 0).len();
    for (boundary, expected) in [(first.len(), 100), (two.len(), 200), (whole.len(), 300)] {
        let path = dir.path().join("cut.avro");
        std::fs::write(&path, &whole[..boundary]).unwrap();
        assert_eq!(rows(&path), Ok(expected), "boundary {boundary}");
    }
    for start in [header, first.len(), two.len()] {
        for offset in 1..=3 {
            let path = dir.path().join("cut.avro");
            std::fs::write(&path, &whole[..start + offset]).unwrap();
            assert_eq!(
                rows(&path),
                Err(format!("'cut.avro' isn't valid — {DAMAGED}")),
                "start {start} offset {offset}"
            );
        }
        let path = dir.path().join("cut.avro");
        std::fs::write(&path, &whole[..start + 5]).unwrap();
        assert_eq!(
            rows(&path),
            Err(format!("'cut.avro' isn't valid — {ENDS_EARLY}")),
            "start {start} offset 5"
        );
    }
}

#[test]
fn a_cut_inside_a_block_header_stays_damaged_and_a_cut_after_it_ends_early_for_null() {
    check(Codec::Null);
}

#[test]
fn a_cut_inside_a_block_header_stays_damaged_and_a_cut_after_it_ends_early_for_deflate() {
    check(Codec::Deflate(DeflateSettings::default()));
}

#[test]
fn a_cut_inside_a_block_header_stays_damaged_and_a_cut_after_it_ends_early_for_snappy() {
    check(Codec::Snappy);
}

#[test]
fn a_cut_inside_a_block_header_stays_damaged_and_a_cut_after_it_ends_early_for_zstandard() {
    check(Codec::Zstandard(ZstandardSettings::default()));
}

#[test]
fn an_overlong_block_count_is_not_reported_as_a_cut_block() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = avro_bytes(Codec::Null, 1);
    bytes.extend([0xff; 12]);
    let path = dir.path().join("cut.avro");
    std::fs::write(&path, &bytes).unwrap();
    let error = rows(&path).unwrap_err();
    assert!(!error.ends_with(DAMAGED), "{error}");
}
