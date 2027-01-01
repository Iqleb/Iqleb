use super::support::*;
use crate::common;
use apache_avro::types::Value;
use apache_avro::{Codec, DeflateSettings, Schema, Writer, ZstandardSettings};

fn avro_bytes(codec: Codec) -> Vec<u8> {
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"r","fields":[{"name":"id","type":"long"},{"name":"name","type":"string"}]}"#,
    )
    .unwrap();
    let mut writer = Writer::with_codec(&schema, Vec::new(), codec).unwrap();
    for i in 0..40i64 {
        writer
            .append_value(Value::Record(vec![
                ("id".to_string(), Value::Long(i)),
                ("name".to_string(), Value::String(format!("name{i}"))),
            ]))
            .unwrap();
    }
    writer.into_inner().unwrap()
}

#[test]
fn a_damaged_avro_data_block_is_refused_in_plain_words_for_every_codec() {
    let dir = tempfile::tempdir().unwrap();
    for codec in [
        Codec::Null,
        Codec::Deflate(DeflateSettings::default()),
        Codec::Snappy,
        Codec::Zstandard(ZstandardSettings::default()),
    ] {
        let bytes = avro_bytes(codec);
        let found = mutants(
            dir.path(),
            "bad.avro",
            &bytes,
            avro_data_blocks(&bytes),
            0x40,
        );
        assert_damage_wording(
            &found,
            "expected an Avro object container file: a data block is damaged",
            "avro-data-block-damaged",
        );
    }
}

#[test]
fn an_avro_block_with_a_negative_length_or_a_wrong_sync_marker_is_refused_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = avro_bytes(Codec::Deflate(DeflateSettings::default()));
    let blocks = avro_data_blocks(&bytes);

    let mut negative = bytes.clone();
    negative[blocks.start + 1] = 1;
    let mut sync = bytes.clone();
    *sync.last_mut().unwrap() ^= 0x40;
    for (name, damaged) in [("negative.avro", negative), ("sync.avro", sync)] {
        refused_ending(
            dir.path(),
            name,
            damaged,
            "expected an Avro object container file: a data block is damaged",
        );
    }
}

#[test]
fn an_unsupported_avro_codec_keeps_its_own_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = avro_bytes(Codec::Deflate(DeflateSettings::default()));
    let at = bytes
        .windows(7)
        .position(|window| window == b"deflate")
        .unwrap();
    bytes[at + 1] = b'%';
    refused_ending(
        dir.path(),
        "codec.avro",
        bytes,
        "the Avro codec 'd%flate' isn't supported — Iqleb reads null, deflate, snappy and zstandard.",
    );
}

#[test]
fn a_value_cut_inside_an_avro_block_is_refused_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    for bytes in [
        avro_scored_bytes(Codec::Null),
        avro_scored_bytes(Codec::Deflate(DeflateSettings::default())),
        avro_nested_bytes(),
    ] {
        let wordings = avro_sweep(dir.path(), &bytes, avro_data_blocks(&bytes));
        assert!(wordings.iter().any(|w| w == "a data block is damaged"));
    }
}

fn without_last_byte_of_the_block(bytes: &[u8]) -> Vec<u8> {
    let blocks = avro_data_blocks(bytes);
    let body = &bytes[blocks.start..];
    let count_end = body.iter().position(|b| b & 0x80 == 0).unwrap() + 1;
    let size_end = count_end
        + body[count_end..]
            .iter()
            .position(|b| b & 0x80 == 0)
            .unwrap()
        + 1;
    let mut size = 0u64;
    for (shift, byte) in body[count_end..size_end].iter().enumerate() {
        size |= u64::from(byte & 0x7f) << (7 * shift);
    }
    let size = (size >> 1) as usize;
    let data = &body[size_end..size_end + size];
    let sync = &body[size_end + size..];
    [
        &bytes[..blocks.start],
        &body[..count_end],
        &varint(size as i64 - 1),
        &data[..size - 1],
        sync,
    ]
    .concat()
}

fn single_column_avro(column: &str, value: Value) -> Vec<u8> {
    let schema = Schema::parse_str(&format!(
        r#"{{"type":"record","name":"r","fields":[{{"name":"v","type":{column}}}]}}"#
    ))
    .unwrap();
    let mut writer = Writer::new(&schema, Vec::new()).unwrap();
    writer
        .append_value(Value::Record(vec![("v".to_string(), value)]))
        .unwrap();
    writer.into_inner().unwrap()
}

#[test]
fn a_value_cut_inside_its_block_is_a_damaged_block_for_every_type() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (r#""bytes""#, Value::Bytes(b"abcdef".to_vec())),
        (r#""float""#, Value::Float(1.5)),
        (r#""double""#, Value::Double(1.5)),
        (
            r#"{"type":"fixed","name":"f4","size":4}"#,
            Value::Fixed(4, b"abcd".to_vec()),
        ),
        (
            r#"{"type":"fixed","name":"d12","size":12,"logicalType":"duration"}"#,
            Value::Fixed(12, vec![0; 12]),
        ),
    ];
    for (column, value) in cases {
        let bytes = without_last_byte_of_the_block(&single_column_avro(column, value));
        let path = common::write_file(dir.path(), "cut.avro", bytes);
        let error = convert_error(&path).unwrap();
        assert!(
            error
                .to_string()
                .ends_with("expected an Avro object container file: a data block is damaged"),
            "{column}: {error}"
        );
    }
}
