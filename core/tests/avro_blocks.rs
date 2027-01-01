use super::avro_support::{record, write_avro, zigzag, SCALAR_SCHEMA, TEXT_ROW_SCHEMA};
use crate::common;
use crate::common::error_fields::convert_error;
use apache_avro::types::Value;
use apache_avro::{Codec, DeflateSettings, ZstandardSettings};
use arrow::array::BinaryArray;
use common::{convert_to, inspect};
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::fs::File;
use std::path::Path;

#[test]
fn every_enabled_avro_codec_reads() {
    let dir = tempfile::tempdir().unwrap();
    let codecs = [
        ("null", Codec::Null),
        ("deflate", Codec::Deflate(DeflateSettings::default())),
        ("snappy", Codec::Snappy),
        ("zstandard", Codec::Zstandard(ZstandardSettings::default())),
    ];
    for (name, codec) in codecs {
        let path = dir.path().join(format!("{name}.avro"));
        write_avro(
            &path,
            SCALAR_SCHEMA,
            [record([
                ("id", Value::Long(1)),
                ("score", Value::Union(1, Box::new(Value::Double(1.25)))),
                ("name", Value::String(name.into())),
                ("active", Value::Boolean(true)),
                ("joined", Value::Date(0)),
                ("seen", Value::TimestampMicros(0)),
            ])],
            codec,
        );
        let info = iqleb_core::inspect(&path, None)
            .unwrap_or_else(|error| panic!("{name} codec should read: {error}"));
        assert_eq!(info.sample[0][2].as_deref(), Some(name));
    }
}

#[test]
fn more_than_one_engine_batch_streams_without_truncation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.avro");
    let schema = r#"{"type":"record","name":"Row","fields":[{"name":"id","type":"long"},{"name":"raw","type":"bytes"}]}"#;
    let rows = (0i64..8_193).map(|id| {
        record([
            ("id", Value::Long(id)),
            ("raw", Value::Bytes(id.to_le_bytes().to_vec())),
        ])
    });
    write_avro(
        &path,
        schema,
        rows,
        Codec::Deflate(DeflateSettings::default()),
    );

    let jsonl = convert_to(&path, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(jsonl).unwrap().lines().count(),
        8_193
    );
    let parquet = convert_to(&path, OutputFormat::Parquet);
    let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(parquet).unwrap())
        .unwrap()
        .build()
        .unwrap();
    let mut id = 0i64;
    for batch in reader {
        let batch = batch.unwrap();
        let bytes = batch
            .column(1)
            .as_any()
            .downcast_ref::<BinaryArray>()
            .unwrap();
        for value in bytes.iter() {
            assert_eq!(value, Some(id.to_le_bytes().as_slice()));
            id += 1;
        }
    }
    assert_eq!(id, 8_193);
}

const BLOCK_CODECS: [&str; 4] = ["null", "deflate", "snappy", "zstandard"];
const BLOCK_SYNC: [u8; 16] = [0x5a; 16];

fn compress_block(codec: &str, data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    match codec {
        "null" => data.to_vec(),
        "deflate" => {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(data).unwrap();
            encoder.finish().unwrap()
        }
        "snappy" => {
            let mut out = snap::raw::Encoder::new().compress_vec(data).unwrap();
            let mut crc = flate2::Crc::new();
            crc.update(data);
            out.extend(crc.sum().to_be_bytes());
            out
        }
        "zstandard" => zstd::encode_all(data, 0).unwrap(),
        other => panic!("unknown codec {other}"),
    }
}

fn long_block(codec: &str, values: &[i64]) -> Vec<u8> {
    let data: Vec<u8> = values.iter().flat_map(|value| zigzag(*value)).collect();
    raw_block(
        values.len() as i64,
        &compress_block(codec, &data),
        &BLOCK_SYNC,
    )
}

fn raw_block(count: i64, payload: &[u8], sync: &[u8; 16]) -> Vec<u8> {
    let mut out = zigzag(count);
    out.extend(zigzag(payload.len() as i64));
    out.extend(payload);
    out.extend(sync);
    out
}

fn long_container(codec: &str, blocks: &[Vec<u8>]) -> Vec<u8> {
    let schema = r#"{"type":"record","name":"r","fields":[{"name":"v","type":"long"}]}"#;
    let mut out = b"Obj\x01".to_vec();
    out.extend(zigzag(2));
    for (key, value) in [("avro.schema", schema), ("avro.codec", codec)] {
        out.extend(zigzag(key.len() as i64));
        out.extend(key.as_bytes());
        out.extend(zigzag(value.len() as i64));
        out.extend(value.as_bytes());
    }
    out.extend(zigzag(0));
    out.extend(BLOCK_SYNC);
    for block in blocks {
        out.extend(block);
    }
    out
}

fn converted_longs(dir: &Path, name: &str, bytes: Vec<u8>) -> (Vec<String>, Option<u64>) {
    let path = common::write_file(dir, name, bytes);
    let csv = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    let rows = csv.lines().skip(1).map(str::to_string).collect();
    (rows, inspect(&path).row_count)
}

fn empty_block(codec: &str) -> Vec<u8> {
    long_block(codec, &[])
}

#[test]
fn zero_count_blocks_are_skipped_for_every_codec() {
    let dir = tempfile::tempdir().unwrap();
    for codec in BLOCK_CODECS {
        let cases = [
            (
                "first",
                vec![empty_block(codec), long_block(codec, &[1, 2])],
                2,
            ),
            (
                "middle",
                vec![
                    long_block(codec, &[1, 2]),
                    empty_block(codec),
                    long_block(codec, &[3]),
                ],
                3,
            ),
            (
                "last",
                vec![long_block(codec, &[1, 2]), empty_block(codec)],
                2,
            ),
            (
                "repeated",
                vec![
                    empty_block(codec),
                    empty_block(codec),
                    long_block(codec, &[7]),
                    empty_block(codec),
                    empty_block(codec),
                    long_block(codec, &[8, 9]),
                ],
                3,
            ),
            ("only", vec![empty_block(codec)], 0),
        ];
        for (name, blocks, expected) in cases {
            let label = format!("{codec} zero-count block {name}");
            let bytes = long_container(codec, &blocks);
            let (rows, count) = converted_longs(dir.path(), &format!("{codec}-{name}.avro"), bytes);
            assert_eq!(rows.len(), expected, "{label}: {rows:?}");
            assert_eq!(count, Some(expected as u64), "{label}");
        }
    }
}

#[test]
fn rows_after_a_zero_count_block_keep_their_values_and_order() {
    let dir = tempfile::tempdir().unwrap();
    for codec in BLOCK_CODECS {
        let blocks = [
            empty_block(codec),
            long_block(codec, &[1, 2]),
            empty_block(codec),
            long_block(codec, &[3]),
        ];
        let (rows, _) = converted_longs(dir.path(), "values.avro", long_container(codec, &blocks));
        assert_eq!(rows, ["1", "2", "3"], "{codec}");
    }
}

fn refused_conversion(dir: &Path, name: &str, bytes: Vec<u8>) -> iqleb_core::IqlebError {
    convert_error(&common::write_file(dir, name, bytes))
}

#[test]
fn zero_count_block_with_a_payload_is_refused_as_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let null_with_payload = vec![raw_block(0, &[2, 4], &BLOCK_SYNC), long_block("null", &[1])];
    let deflate_with_payload = vec![
        raw_block(0, &compress_block("deflate", &[2, 4]), &BLOCK_SYNC),
        long_block("deflate", &[1]),
    ];
    for (codec, blocks) in [
        ("null", null_with_payload),
        ("deflate", deflate_with_payload),
    ] {
        let error = refused_conversion(dir.path(), "payload.avro", long_container(codec, &blocks));
        assert!(
            error.to_string().contains("zero-record block"),
            "{codec}: {error}"
        );
    }
}

#[test]
fn zero_count_block_with_a_wrong_sync_marker_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let blocks = vec![raw_block(0, &[], &[0x11; 16]), long_block("null", &[1])];
    let error = refused_conversion(dir.path(), "sync.avro", long_container("null", &blocks));
    assert!(error.to_string().contains("sync marker"), "{error}");
}

#[test]
fn an_empty_snappy_block_without_room_for_its_checksum_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for length in 0..=4 {
        let blocks = vec![
            raw_block(0, &vec![0; length], &BLOCK_SYNC),
            long_block("snappy", &[1]),
        ];
        let error = refused_conversion(
            dir.path(),
            "short-snappy.avro",
            long_container("snappy", &blocks),
        );
        assert!(
            error.to_string().contains("zero-record block"),
            "{length}: {error}"
        );
    }
}

#[test]
fn truncated_zero_count_block_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = long_container("null", &[long_block("null", &[1])]);
    bytes.extend(zigzag(0));
    bytes.extend(zigzag(0));
    bytes.extend(&BLOCK_SYNC[..8]);
    let error = refused_conversion(dir.path(), "truncated.avro", bytes);
    assert!(error.to_string().contains("zero-record block"), "{error}");
}

#[test]
fn negative_block_count_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let blocks = vec![
        long_block("null", &[1]),
        raw_block(-1, &zigzag(5), &BLOCK_SYNC),
    ];
    refused_conversion(dir.path(), "negative.avro", long_container("null", &blocks));
}

#[test]
fn header_with_the_most_negative_metadata_count_is_refused_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"Obj\x01".to_vec();
    bytes.extend([0xff; 9]);
    bytes.push(0x01);
    bytes.extend(zigzag(0));
    bytes.extend(BLOCK_SYNC);
    let outcome =
        std::panic::catch_unwind(|| refused_conversion(dir.path(), "min-count.avro", bytes));
    assert!(outcome.is_ok(), "a hostile header count must not panic");
}

#[test]
fn header_metadata_past_the_buffering_cap_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let chunk = vec![b'x'; 33 * 1024 * 1024];
    let mut bytes = b"Obj\x01".to_vec();
    bytes.extend(zigzag(2));
    for key in ["a", "b"] {
        bytes.extend(zigzag(key.len() as i64));
        bytes.extend(key.as_bytes());
        bytes.extend(zigzag(chunk.len() as i64));
        bytes.extend(&chunk);
    }
    bytes.extend(zigzag(0));
    bytes.extend(BLOCK_SYNC);
    refused_conversion(dir.path(), "big-header.avro", bytes);
}

#[test]
fn the_same_rows_in_one_mebibyte_blocks_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("blocks.avro");
    write_avro(
        &path,
        TEXT_ROW_SCHEMA,
        (0..70_000).map(|i| {
            record([
                ("i", Value::Long(i)),
                ("s", Value::String("x".repeat(1000))),
            ])
        }),
        Codec::Null,
    );
    let output = convert_to(&path, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(output).unwrap().lines().count(),
        70_000
    );
}
