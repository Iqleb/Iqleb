use super::support::{
    bson_doc, column_types, convert_ok, mp_array, mp_map, mp_str, rows, write, BINARY_FORMATS,
};
use crate::common::options::options_for;
use iqleb_core::OutputFormat;
use serde_json::json;

fn encode(source: &std::path::Path, to: OutputFormat) -> std::path::PathBuf {
    match to {
        OutputFormat::Msgpack => convert_ok(&convert_ok(source, OutputFormat::Cbor), to),
        _ => convert_ok(source, to),
    }
}

fn typed_messagepack(dir: &std::path::Path) -> std::path::PathBuf {
    let stamp = [vec![0xd6, 0xff], 1_700_000_000u32.to_be_bytes().to_vec()].concat();
    write(
        dir,
        "typed.msgpack",
        &mp_array(&[mp_map(&[
            ("id", vec![1]),
            ("blob", vec![0xc4, 3, 1, 2, 3]),
            ("when", stamp),
            ("note", mp_str("x")),
        ])]),
    )
}

#[test]
fn binary_and_timestamp_columns_are_written_natively_and_read_back_typed() {
    let dir = tempfile::tempdir().unwrap();
    let source = typed_messagepack(dir.path());
    for to in BINARY_FORMATS {
        let encoded = encode(&source, to);
        assert_eq!(
            column_types(&encoded),
            vec![
                ("id".to_string(), "integer".to_string()),
                ("blob".to_string(), "binary".to_string()),
                ("when".to_string(), "timestamp".to_string()),
                ("note".to_string(), "string".to_string())
            ],
            "{to:?}"
        );
        assert_eq!(
            rows(&encoded),
            vec![json!({
                "id": 1, "blob": "base64:AQID", "when": "2023-11-14T22:13:20", "note": "x"
            })],
            "{to:?}"
        );
    }
}

#[test]
fn messagepack_writes_one_array_of_maps_with_native_binary_and_timestamp_types() {
    let dir = tempfile::tempdir().unwrap();
    let source = typed_messagepack(dir.path());
    let encoded = std::fs::read(encode(&source, OutputFormat::Msgpack)).unwrap();
    let expected = mp_array(&[mp_map(&[
        ("id", vec![1]),
        ("blob", vec![0xc4, 3, 1, 2, 3]),
        (
            "when",
            [vec![0xd6, 0xff], 1_700_000_000u32.to_be_bytes().to_vec()].concat(),
        ),
        ("note", mp_str("x")),
    ])]);
    assert_eq!(encoded[0], 0xdd);
    assert_eq!(&encoded[1..5], &1u32.to_be_bytes());
    assert_eq!(&encoded[5..], &expected[1..]);
}

#[test]
fn cbor_writes_an_indefinite_array_with_byte_strings_and_epoch_tags() {
    let dir = tempfile::tempdir().unwrap();
    let source = typed_messagepack(dir.path());
    let encoded = std::fs::read(convert_ok(&source, OutputFormat::Cbor)).unwrap();
    assert_eq!(encoded.first(), Some(&0x9f));
    assert_eq!(encoded.last(), Some(&0xff));
    assert!(encoded.windows(4).any(|w| w == [0x43, 1, 2, 3]));
    let tag = [0xc1, 0x1a, 0x65, 0x53, 0xf1, 0x00];
    assert!(encoded.windows(tag.len()).any(|w| w == tag));
}

#[test]
fn bson_writes_one_document_per_row_with_native_binary_and_datetime_elements() {
    let dir = tempfile::tempdir().unwrap();
    let source = typed_messagepack(dir.path());
    let encoded = std::fs::read(convert_ok(&source, OutputFormat::Bson)).unwrap();
    let expected = bson_doc(&[
        (0x10, "id", 1i32.to_le_bytes().to_vec()),
        (
            0x05,
            "blob",
            [3i32.to_le_bytes().to_vec(), vec![0], vec![1, 2, 3]].concat(),
        ),
        (0x09, "when", 1_700_000_000_000i64.to_le_bytes().to_vec()),
        (
            0x02,
            "note",
            [2i32.to_le_bytes().to_vec(), b"x\0".to_vec()].concat(),
        ),
    ]);
    assert_eq!(encoded, expected);
}

#[test]
fn sub_second_instants_survive_every_format_to_the_microsecond() {
    let dir = tempfile::tempdir().unwrap();
    let nanos = 123_456_789u64;
    let packed = (nanos << 34) | 1_700_000_000;
    let stamp = [vec![0xd7, 0xff], packed.to_be_bytes().to_vec()].concat();
    let source = write(
        dir.path(),
        "precise.msgpack",
        &mp_array(&[mp_map(&[("when", stamp)])]),
    );
    let expected = vec![json!({"when": "2023-11-14T22:13:20.123456"})];
    assert_eq!(rows(&source), expected);
    for to in [OutputFormat::Msgpack, OutputFormat::Cbor] {
        assert_eq!(rows(&encode(&source, to)), expected, "{to:?}");
    }
    assert_eq!(
        rows(&convert_ok(&source, OutputFormat::Bson)),
        vec![json!({"when": "2023-11-14T22:13:20.123"})],
        "BSON datetimes hold milliseconds"
    );
}

#[test]
fn an_unsigned_text_column_round_trips_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let source = write(dir.path(), "wide.jsonl", b"{\"v\":18446744073709551615}\n");
    for to in BINARY_FORMATS {
        assert_eq!(
            rows(&convert_ok(&source, to)),
            vec![json!({"v": "18446744073709551615"})],
            "{to:?}"
        );
    }
}

#[test]
fn compressed_output_names_are_refused_for_binary_formats() {
    let dir = tempfile::tempdir().unwrap();
    let source = write(dir.path(), "in.jsonl", b"{\"a\":1}\n");
    for to in BINARY_FORMATS {
        let output = dir.path().join(format!("out.{}.gz", to.extension()));
        let options = options_for(to);
        let error = iqleb_core::convert(&source, &output, &options, |_| {})
            .expect_err("a compressed name is refused");
        assert!(error.to_string().contains("never compressed"), "{error}");
    }
}

#[test]
fn cbor_uses_date_text_when_float_seconds_shift_the_microsecond() {
    let dir = tempfile::tempdir().unwrap();
    let input = mp_array(&[
        timestamp_record(-16_725_225_600, 123_456_000),
        timestamp_record(16_725_225_600, 123_456_000),
        timestamp_record(16_725_225_600, 500_000_000),
    ]);
    let source = write(dir.path(), "distant.msgpack", &input);
    let output = convert_ok(&source, OutputFormat::Cbor);
    let encoded = std::fs::read(&output).unwrap();
    for date in ["1440-01-01T00:00:00.123456Z", "2500-01-01T00:00:00.123456Z"] {
        let tagged = [vec![0xc0], super::support::cb_text(date)].concat();
        assert!(encoded.windows(tagged.len()).any(|w| w == tagged), "{date}");
    }
    let numeric = [vec![0xc1, 0xfb], 16_725_225_600.5f64.to_be_bytes().to_vec()].concat();
    assert!(encoded.windows(numeric.len()).any(|w| w == numeric));
    assert_eq!(rows(&output), rows(&source));
}

#[test]
fn cbor_refuses_date_text_outside_four_digit_years_before_publishing() {
    for seconds in [-62_167_219_201i64, 253_402_300_800] {
        let dir = tempfile::tempdir().unwrap();
        let source = write(
            dir.path(),
            "outside.msgpack",
            &mp_array(&[timestamp_record(seconds, 123_457_000)]),
        );
        let error = super::support::try_convert(&source, OutputFormat::Cbor).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("outside the range CBOR date-time text can hold"),
            "{error}"
        );
        assert!(!source.with_extension("out.cbor").exists());
    }
}

fn timestamp_record(seconds: i64, nanos: u32) -> Vec<u8> {
    let stamp = [
        vec![0xc7, 12, 0xff],
        nanos.to_be_bytes().to_vec(),
        seconds.to_be_bytes().to_vec(),
    ]
    .concat();
    mp_map(&[("when", stamp)])
}
