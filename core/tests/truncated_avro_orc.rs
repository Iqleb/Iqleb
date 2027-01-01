use crate::common::cut_file::{assert_ends_early, refusals, tag};
use crate::common::parallel;
use apache_avro::types::Value;
use apache_avro::{Codec, Schema, Writer};

const SCHEMA: &str = r#"{"type":"record","name":"r","fields":[{"name":"a","type":"long"},{"name":"t","type":"string"}]}"#;
const ORC_FIXTURE: &str = "tests/fixtures/orc-type-changes/multi-stripe.orc";

fn avro_bytes(codec: Codec, blocks: usize) -> Vec<u8> {
    let schema = Schema::parse_str(SCHEMA).unwrap();
    let mut writer = Writer::with_codec(&schema, Vec::new(), codec).unwrap();
    for block in 0..blocks {
        for id in 0..200i64 {
            let row = Value::Record(vec![
                ("a".to_string(), Value::Long(id)),
                ("t".to_string(), Value::String(format!("row {block} {id}"))),
            ]);
            writer.append_value(row).unwrap();
        }
        writer.flush().unwrap();
    }
    writer.into_inner().unwrap()
}

fn block_header_len(bytes: &[u8], start: usize) -> usize {
    let mut length = 0;
    for _ in 0..2 {
        while bytes[start + length] & 0x80 != 0 {
            length += 1;
        }
        length += 1;
    }
    length
}

#[test]
fn an_avro_file_cut_inside_a_block_or_its_sync_marker_ends_early() {
    let dir = tempfile::tempdir().unwrap();
    let whole = avro_bytes(Codec::Null, 1);
    let header = avro_bytes(Codec::Null, 0).len();
    for cut in [
        header + (whole.len() - header) / 2,
        whole.len() - 8,
        whole.len() - 1,
        header + 1 + block_header_len(&whole, header),
    ] {
        let path = dir.path().join("cut.avro");
        std::fs::write(&path, &whole[..cut]).unwrap();
        assert_ends_early(&path, &format!("cut {cut}"));
    }
}

#[test]
fn an_avro_file_cut_inside_its_header_ends_early() {
    let dir = tempfile::tempdir().unwrap();
    let whole = avro_bytes(Codec::Null, 1);
    let header = avro_bytes(Codec::Null, 0).len();
    for cut in 4..header {
        let path = dir.path().join("cut.avro");
        std::fs::write(&path, &whole[..cut]).unwrap();
        assert_ends_early(&path, &format!("cut {cut}"));
    }
}

#[test]
fn only_a_cut_inside_a_block_header_is_called_damaged() {
    for codec in [Codec::Null, Codec::Snappy] {
        let whole = avro_bytes(codec, 2);
        let starts = [avro_bytes(codec, 0).len(), avro_bytes(codec, 1).len()];
        parallel::for_each(&Vec::from_iter(4..whole.len()), |&cut| {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("cut.avro");
            std::fs::write(&path, &whole[..cut]).unwrap();
            let inside_header = starts
                .iter()
                .any(|&start| cut > start && cut < start + block_header_len(&whole, start));
            let expected = if inside_header {
                "avro-data-block-damaged"
            } else {
                "file-ends-early"
            };
            for error in refusals(&path) {
                assert_eq!(tag(&error), expected, "cut {cut}: {error}");
            }
        });
    }
}

#[test]
fn a_complete_avro_file_followed_by_a_stray_byte_stays_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let whole = avro_bytes(Codec::Null, 1);
    for tail in [&b"\n"[..], b"\0", b"\x80"] {
        let mut bytes = whole.clone();
        bytes.extend(tail);
        let path = dir.path().join("stray.avro");
        std::fs::write(&path, &bytes).unwrap();
        let errors = refusals(&path);
        assert_eq!(errors.len(), 2, "{tail:?}");
        for error in errors {
            assert_eq!(tag(&error), "avro-data-block-damaged", "{tail:?}: {error}");
        }
    }
}

#[test]
fn an_avro_file_cut_inside_a_zero_record_block_keeps_the_zero_record_wording() {
    let dir = tempfile::tempdir().unwrap();
    let whole = avro_bytes(Codec::Null, 1);
    let sync = whole[whole.len() - 16..].to_vec();
    for kept in [0, 4, 15] {
        let mut bytes = whole.clone();
        bytes.extend([0, 0]);
        bytes.extend(&sync[..kept]);
        let path = dir.path().join("zero.avro");
        std::fs::write(&path, &bytes).unwrap();
        for error in refusals(&path) {
            assert_eq!(error.kind(), "read-failed", "kept {kept}: {error}");
            assert!(
                error.to_string().contains("zero-record block is truncated"),
                "kept {kept}: {error}"
            );
        }
    }
}

#[test]
fn a_wrong_sync_marker_between_blocks_stays_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let whole = avro_bytes(Codec::Null, 2);
    let first = avro_bytes(Codec::Null, 1).len();
    let mut bytes = whole.clone();
    bytes[first - 1] ^= 0x01;
    let path = dir.path().join("wrong-sync.avro");
    std::fs::write(&path, &bytes).unwrap();
    let errors = refusals(&path);
    assert_eq!(errors.len(), 2);
    for error in errors {
        assert_eq!(tag(&error), "avro-data-block-damaged", "{error}");
    }
}

#[test]
fn an_orc_file_cut_anywhere_after_its_header_ends_early() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(ORC_FIXTURE).unwrap();
    let path = dir.path().join("cut.orc");
    let offsets = (4..bytes.len() - 64)
        .step_by(97)
        .chain(bytes.len() - 64..bytes.len());
    for cut in offsets {
        std::fs::write(&path, &bytes[..cut]).unwrap();
        assert_ends_early(&path, &format!("cut {cut}"));
    }
}

#[test]
fn an_orc_file_with_a_damaged_footer_and_an_intact_tail_stays_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = std::fs::read(ORC_FIXTURE).unwrap();
    let length = bytes.len();
    let postscript = usize::from(bytes[length - 1]);
    let footer_end = length - 1 - postscript;
    bytes[footer_end - 3] ^= 0xff;
    let path = dir.path().join("damaged.orc");
    std::fs::write(&path, &bytes).unwrap();
    let errors = refusals(&path);
    assert!(!errors.is_empty());
    for error in errors {
        assert_ne!(tag(&error), "file-ends-early", "{error}");
    }
}

#[test]
fn a_complete_orc_file_followed_by_extra_bytes_stays_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let whole = std::fs::read(ORC_FIXTURE).unwrap();
    for tail in [
        &b"\n"[..],
        b"\0",
        b"xx",
        b"ORC",
        b"\xff\xfe\xfd\xfc\xfb\xfa\xf9\xf8",
    ] {
        let mut bytes = whole.clone();
        bytes.extend(tail);
        let path = dir.path().join("extra.orc");
        std::fs::write(&path, &bytes).unwrap();
        let errors = refusals(&path);
        assert_eq!(errors.len(), 2, "{tail:?}");
        for error in errors {
            assert_eq!(tag(&error), "orc-undecodable", "{tail:?}: {error}");
        }
    }
}
