use super::support::*;
use crate::common::error_fields::tag;
use crate::common::options::options_for;
use iqleb_core::OutputFormat;
use orc_rust::proto::r#type::Kind;
use prost::Message;
use std::path::Path;

#[test]
fn malformed_orc_returns_an_error_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let garbage = dir.path().join("garbage.orc");
    std::fs::write(&garbage, b"ORC\0").unwrap();

    let valid = dir.path().join("valid.orc");
    write_orc(&valid);
    let bytes = std::fs::read(&valid).unwrap();
    let truncated = dir.path().join("truncated.orc");
    std::fs::write(&truncated, &bytes[..bytes.len().saturating_sub(8)]).unwrap();

    for path in [garbage, truncated] {
        let outcome = std::panic::catch_unwind(|| iqleb_core::inspect(&path, None));
        assert!(outcome.is_ok(), "{} panicked", path.display());
        assert!(
            outcome.unwrap().is_err(),
            "{} unexpectedly read",
            path.display()
        );
    }
}

fn write_orc_with_root(input: &Path, output: &Path, root: Option<Kind>) {
    let bytes = std::fs::read(input).expect("read ORC fixture");
    let (mut postscript, postscript_start) = read_postscript(&bytes);
    let footer_start = postscript_start - postscript.footer_length.unwrap() as usize;
    let mut footer = orc_rust::proto::Footer::decode(&bytes[footer_start..postscript_start])
        .expect("decode ORC footer");
    match root {
        Some(kind) => footer.types[0].kind = Some(kind.into()),
        None => footer.types.clear(),
    }
    let footer_bytes = footer.encode_to_vec();
    postscript.footer_length = Some(footer_bytes.len() as u64);
    let mut packed = bytes[..footer_start].to_vec();
    packed.extend_from_slice(&footer_bytes);
    write_with_postscript(output, packed, &postscript);
}

fn assert_refused_as_not_a_table(path: &Path, expected_tag: &str, sentence: &str) {
    let converted = iqleb_core::convert(
        path,
        &path.with_extension("csv"),
        &options_for(OutputFormat::Csv),
        |_| {},
    )
    .unwrap_err();
    let inspected = iqleb_core::inspect(path, None).unwrap_err();
    for error in [converted, inspected] {
        let text = error.to_string();
        assert!(text.ends_with(sentence), "{text}");
        assert!(
            !text.contains("panicked") && !text.contains("assertion"),
            "{text}"
        );
        assert_eq!(tag(&error).as_deref(), Some(expected_tag), "{text}");
    }
}

#[test]
fn a_root_type_that_is_not_a_struct_is_refused_without_panic_text() {
    let dir = tempfile::tempdir().unwrap();
    let valid = dir.path().join("valid.orc");
    write_orc(&valid);
    for (name, kind, root) in [
        ("boolean.orc", Kind::Boolean, "boolean"),
        ("list.orc", Kind::List, "array"),
        ("byte.orc", Kind::Byte, "tinyint"),
        ("short.orc", Kind::Short, "smallint"),
        ("long.orc", Kind::Long, "bigint"),
        ("union.orc", Kind::Union, "uniontype"),
        (
            "timestampinstant.orc",
            Kind::TimestampInstant,
            "timestamp with local time zone",
        ),
    ] {
        let path = dir.path().join(name);
        write_orc_with_root(&valid, &path, Some(kind));
        let sentence = format!(
            "Iqleb reads ORC files whose root type is a struct; this file's root is {root}"
        );
        assert_refused_as_not_a_table(&path, "orc-top-level-not-struct", &sentence);
    }
    let path = dir.path().join("empty.orc");
    write_orc_with_root(&valid, &path, None);
    assert_refused_as_not_a_table(
        &path,
        "orc-undecodable",
        "the ORC reader could not decode this file; it is probably damaged",
    );
}

#[test]
fn an_orc_file_cut_in_its_tail_is_refused_as_ending_early_without_library_wording() {
    let dir = tempfile::tempdir().unwrap();
    let whole = dir.path().join("whole.orc");
    write_orc(&whole);
    let bytes = std::fs::read(&whole).unwrap();
    for cut in [
        bytes.len() / 2,
        bytes.len() - 20,
        bytes.len() - 8,
        bytes.len() - 1,
    ] {
        let path = dir.path().join("cut.orc");
        std::fs::write(&path, &bytes[..cut]).unwrap();
        let error = iqleb_core::inspect(&path, None).unwrap_err();
        let text = error.to_string();
        assert_eq!(error.kind(), "invalid-data", "{cut}: {text}");
        assert!(
            text.ends_with(
                "expected ORC file: the file ends early, so it looks incomplete; download or copy it again"
            ),
            "{cut}: {text}"
        );
        assert_eq!(
            tag(&error).as_deref(),
            Some("file-ends-early"),
            "{cut}: {text}"
        );
    }
}

fn orc_with_tail(
    footer: &[u8],
    footer_length: u64,
    compression: orc_rust::proto::CompressionKind,
) -> Vec<u8> {
    let postscript = orc_rust::proto::PostScript {
        footer_length: Some(footer_length),
        compression: Some(compression.into()),
        compression_block_size: Some(256 * 1024),
        magic: Some("ORC".to_string()),
        ..Default::default()
    }
    .encode_to_vec();
    let mut bytes = b"ORC".to_vec();
    bytes.extend(footer);
    bytes.extend(&postscript);
    bytes.push(postscript.len() as u8);
    bytes
}

#[test]
fn every_incomplete_orc_tail_is_refused_as_damaged() {
    use orc_rust::proto::CompressionKind::{None as Plain, Zlib};
    let dir = tempfile::tempdir().unwrap();
    let cases = vec![
        ("postscript_past_start", {
            let mut bytes = b"ORC".to_vec();
            bytes.extend([0u8; 10]);
            bytes.extend(b"\x82\xf4\x03\x03ORC");
            bytes.push(250);
            bytes
        }),
        ("footer_past_file", orc_with_tail(&[1, 2, 3], 1000, Plain)),
        ("footer_garbage", orc_with_tail(&[0xff; 12], 12, Plain)),
        ("block_header_cut", orc_with_tail(&[2, 0], 2, Zlib)),
        ("block_overruns", orc_with_tail(&[200, 0, 0], 3, Zlib)),
        ("garbage_tail", {
            let mut bytes = b"ORC".to_vec();
            bytes.extend([0xffu8; 20]);
            bytes.extend(b"\x82\xf4\x03\x03ORC");
            bytes.push(10);
            bytes
        }),
    ];
    for (name, bytes) in cases {
        let path = dir.path().join(format!("{name}.orc"));
        std::fs::write(&path, bytes).unwrap();
        let error = iqleb_core::inspect(&path, None).unwrap_err();
        assert_eq!(error.kind(), "invalid-data", "{name}: {error}");
        assert!(
            error.to_string().ends_with(
                "expected ORC file: the ORC reader could not decode this file; it is probably damaged"
            ),
            "{name}: {error}"
        );
    }
}
