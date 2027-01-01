use super::support::*;
use crate::common::error_fields::tag_text;
use apache_avro::{Codec, DeflateSettings, Schema, Writer};

fn avro_header(bytes: &[u8]) -> std::ops::Range<usize> {
    let blocks = avro_data_blocks(bytes);
    0..blocks.start
}

#[test]
fn a_damaged_avro_header_or_schema_is_refused_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    for bytes in [
        avro_scored_bytes(Codec::Null),
        avro_scored_bytes(Codec::Deflate(DeflateSettings::default())),
        avro_nested_bytes(),
    ] {
        let wordings = avro_sweep(dir.path(), &bytes, avro_header(&bytes));
        for expected in [
            "the header is damaged",
            "the schema is damaged or not valid",
        ] {
            assert!(wordings.iter().any(|w| w == expected), "{expected}");
        }
        for wording in &wordings {
            assert!(
                [
                    "the header is damaged",
                    "the schema is damaged or not valid",
                    "a data block is damaged",
                    "the file ends early, so it looks incomplete; download or copy it again"
                ]
                .contains(&wording.as_str()),
                "{wording}"
            );
        }
    }
}

#[test]
fn a_damaged_avro_header_is_named_by_its_own_detail_tags() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = avro_scored_bytes(Codec::Null);
    let schema = bytes.windows(6).position(|w| w == b"record").unwrap();
    let mut damaged = bytes.clone();
    damaged[schema] ^= 0x40;
    let error = refused_ending(
        dir.path(),
        "schema.avro",
        damaged,
        "expected an Avro object container file: the schema is damaged or not valid",
    );
    assert_eq!(tag_text(&error), "avro-schema-damaged");

    let key = bytes.windows(11).position(|w| w == b"avro.schema").unwrap();
    let mut damaged = bytes.clone();
    damaged[key + 4] ^= 0x40;
    let error = refused_ending(
        dir.path(),
        "key.avro",
        damaged,
        "expected an Avro object container file: the header is damaged",
    );
    assert_eq!(tag_text(&error), "avro-header-damaged");
}

#[test]
fn a_valid_avro_schema_iqleb_cannot_map_keeps_its_own_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"r","fields":[{"name":"d","type":{"type":"bytes","logicalType":"big-decimal"}}]}"#,
    )
    .unwrap();
    let writer = Writer::new(&schema, Vec::new()).unwrap();
    let error = refused_ending(
        dir.path(),
        "bigdecimal.avro",
        writer.into_inner().unwrap(),
        "column 'd' uses Avro big-decimal, whose exponent can expand without a safe text bound",
    );
    assert_eq!(tag_text(&error), "avro-refused");
}

fn schema_key_length_at(bytes: &[u8]) -> usize {
    bytes.windows(11).position(|w| w == b"avro.schema").unwrap() - 1
}

fn with_schema_key_length(bytes: &[u8], length: i64) -> Vec<u8> {
    let at = schema_key_length_at(bytes);
    [&bytes[..at], &varint(length), &bytes[at + 1..]].concat()
}

#[test]
fn a_wrong_avro_magic_keeps_its_text_and_a_huge_header_length_is_a_damaged_header() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = avro_scored_bytes(Codec::Null);
    let mut magic = bytes.clone();
    magic[0] ^= 0x40;
    refused_ending(
        dir.path(),
        "magic.avro",
        magic,
        "expected an Avro object container file: wrong magic in header",
    );

    refused_ending(
        dir.path(),
        "huge.avro",
        with_schema_key_length(&bytes, 1 << 40),
        "expected an Avro object container file: the header is damaged",
    );
}

#[test]
fn a_negative_avro_header_length_is_a_damaged_header() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = avro_scored_bytes(Codec::Null);
    refused_ending(
        dir.path(),
        "negative.avro",
        with_schema_key_length(&bytes, -1),
        "expected an Avro object container file: the header is damaged",
    );
}
