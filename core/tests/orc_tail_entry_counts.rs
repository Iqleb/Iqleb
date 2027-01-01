use crate::common::options::options_for;
use crate::orc_support_files::{orc_of, split_tail, with_tail};
use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use iqleb_core::{convert, IqlebError, OutputFormat};
use orc_rust::proto::{self, CompressionKind};
use prost::Message;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const LIMIT: usize = 1 << 20;
const DAMAGED: &str = "the ORC reader could not decode this file; it is probably damaged";
const OVER_LIMIT: &str = "above Iqleb's 1048576-entry limit";

struct Parts {
    head: Vec<u8>,
    metadata: Vec<u8>,
    footer: Vec<u8>,
    postscript: proto::PostScript,
    stripe_stats: Vec<proto::StripeStatistics>,
    types: usize,
    stripes: usize,
}

fn parts_named(name: &str) -> Parts {
    let ids: ArrayRef = Arc::new(Int64Array::from_iter_values(0..8));
    let bytes = orc_of(&RecordBatch::try_from_iter([(name, ids)]).expect("valid ORC test batch"));
    let (footer_start, postscript, footer) = split_tail(&bytes);
    let metadata_start = footer_start - postscript.metadata_length() as usize;
    let footer_end = footer_start + postscript.footer_length() as usize;
    let metadata = proto::Metadata::decode(&bytes[metadata_start..footer_start]).expect("metadata");
    Parts {
        head: bytes[..metadata_start].to_vec(),
        metadata: bytes[metadata_start..footer_start].to_vec(),
        footer: bytes[footer_start..footer_end].to_vec(),
        postscript,
        stripe_stats: metadata.stripe_stats,
        types: footer.types.len(),
        stripes: footer.stripes.len(),
    }
}

fn parts() -> Parts {
    parts_named("id")
}

fn full_statistics(parts: &Parts) -> Parts {
    let footer = proto::Footer::decode(parts.footer.as_slice()).unwrap();
    let missing = parts.types - footer.statistics.len();
    let stripe = message(0x0a, &flood(0x0a, parts.types));
    Parts {
        head: parts.head.clone(),
        metadata: stripe.repeat(parts.stripes),
        footer: [parts.footer.clone(), flood(0x3a, missing)].concat(),
        postscript: parts.postscript.clone(),
        stripe_stats: vec![proto::StripeStatistics::decode(&stripe[2..]).unwrap(); parts.stripes],
        types: parts.types,
        stripes: parts.stripes,
    }
}

fn varint(mut value: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    while value >= 0x80 {
        bytes.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
    bytes
}

fn message(tag: u8, body: &[u8]) -> Vec<u8> {
    [vec![tag], varint(body.len()), body.to_vec()].concat()
}

fn flood(tag: u8, count: usize) -> Vec<u8> {
    [tag, 0].repeat(count)
}

fn assemble(parts: &Parts, metadata: &[u8], footer: &[u8]) -> Vec<u8> {
    with_tail(
        parts.head.clone(),
        metadata,
        footer,
        parts.postscript.clone(),
    )
}

fn with_footer_tail(parts: &Parts, extra: &[u8]) -> Vec<u8> {
    assemble(
        parts,
        &parts.metadata,
        &[parts.footer.clone(), extra.to_vec()].concat(),
    )
}

fn with_first_stripe_tail(parts: &Parts, extra: &[u8]) -> Vec<u8> {
    let mut first = parts.stripe_stats[0].encode_to_vec();
    first.extend_from_slice(extra);
    let mut metadata = message(0x0a, &first);
    for rest in &parts.stripe_stats[1..] {
        metadata.extend(message(0x0a, &rest.encode_to_vec()));
    }
    assemble(parts, &metadata, &parts.footer)
}

fn run(dir: &Path, name: &str, bytes: &[u8]) -> Result<String, IqlebError> {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write ORC fixture");
    let output = dir.join(format!("{name}.csv"));
    let options = options_for(OutputFormat::Csv);
    convert(&path, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).expect("read converted CSV"))
}

fn assert_refused(result: Result<String, IqlebError>, text: &str) {
    let error = result.expect_err("the tail must be refused");
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(error.to_string().ends_with(text), "{error}");
}

fn expected_csv(dir: &Path) -> String {
    let parts = parts();
    let plain = assemble(&parts, &parts.metadata, &parts.footer);
    run(dir, "plain.orc", &plain).expect("the unchanged tail converts")
}

#[test]
fn the_unchanged_tail_has_exactly_the_counts_the_bounds_allow() {
    let dir = tempfile::tempdir().unwrap();
    let parts = parts();
    let full = full_statistics(&parts);
    let footer = proto::Footer::decode(full.footer.as_slice()).unwrap();
    assert_eq!(footer.statistics.len(), full.types);
    let metadata = proto::Metadata::decode(full.metadata.as_slice()).unwrap();
    assert_eq!(metadata.stripe_stats.len(), full.stripes);
    for stripe in &metadata.stripe_stats {
        assert_eq!(stripe.col_stats.len(), full.types);
    }
    let bytes = assemble(&full, &full.metadata, &full.footer);
    assert!(run(dir.path(), "full.orc", &bytes)
        .unwrap()
        .starts_with("id\n0\n1\n"));
}

#[test]
fn one_footer_statistics_entry_more_than_the_types_is_refused_before_the_decode() {
    let dir = tempfile::tempdir().unwrap();
    let parts = full_statistics(&parts());
    let bytes = with_footer_tail(&parts, &flood(0x3a, 1));
    assert_refused(run(dir.path(), "over.orc", &bytes), DAMAGED);
}

#[test]
fn one_metadata_column_statistics_entry_more_than_the_types_is_refused_before_the_decode() {
    let dir = tempfile::tempdir().unwrap();
    let parts = full_statistics(&parts());
    let bytes = with_first_stripe_tail(&parts, &flood(0x0a, 1));
    assert_refused(run(dir.path(), "over.orc", &bytes), DAMAGED);
}

#[test]
fn one_metadata_stripe_entry_more_than_the_stripes_is_refused_before_the_decode() {
    let dir = tempfile::tempdir().unwrap();
    let parts = full_statistics(&parts());
    let metadata = [parts.metadata.clone(), flood(0x0a, 1)].concat();
    let bytes = assemble(&parts, &metadata, &parts.footer);
    assert_refused(run(dir.path(), "over.orc", &bytes), DAMAGED);
}

#[test]
fn every_footer_list_one_over_the_limit_is_refused_with_the_limit_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let parts = parts();
    for tag in [0x1a, 0x22, 0x2a] {
        let bytes = with_footer_tail(&parts, &flood(tag, LIMIT + 1));
        assert_refused(run(dir.path(), "over.orc", &bytes), OVER_LIMIT);
    }
}

#[test]
fn unknown_footer_fields_and_trailing_wire_forms_convert_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let expected = expected_csv(dir.path());
    let parts = parts();
    let mut extra = vec![0x78, 0x05];
    extra.extend([0x79, 1, 2, 3, 4, 5, 6, 7, 8]);
    extra.extend(message(0x7a, b"x"));
    extra.extend([0xa5, 0x01, 1, 2, 3, 4]);
    extra.extend([0x6b, 0x08, 0x01, 0x6c]);
    let bytes = with_footer_tail(&parts, &extra);
    assert_eq!(run(dir.path(), "extra.orc", &bytes).unwrap(), expected);
}

#[test]
fn a_column_named_with_another_sentence_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    for name in [format!("{DAMAGED} é"), format!("5 types {OVER_LIMIT}")] {
        let parts = parts_named(&name);
        let bytes = assemble(&parts, &parts.metadata, &parts.footer);
        let csv = run(dir.path(), "named.orc", &bytes).expect("a valid file converts");
        assert!(csv.starts_with(&format!("{name}\n")), "{csv}");
    }
}

#[test]
fn a_directory_named_like_an_orc_file_keeps_the_operating_system_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("folder.orc");
    std::fs::create_dir(&path).unwrap();
    let options = options_for(OutputFormat::Csv);
    let error = convert(&path, &dir.path().join("out.csv"), &options, |_| {}).unwrap_err();
    assert!(!error.to_string().contains("entry limit"), "{error}");
    assert!(!error.to_string().ends_with(DAMAGED), "{error}");
}

fn framed(block: &[u8]) -> Vec<u8> {
    let header = (block.len() as u32) << 1;
    [header.to_le_bytes()[..3].to_vec(), block.to_vec()].concat()
}

fn compress(kind: CompressionKind, bytes: &[u8]) -> Vec<u8> {
    let block = match kind {
        CompressionKind::Zlib => {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
        CompressionKind::Snappy => snap::raw::Encoder::new().compress_vec(bytes).unwrap(),
        CompressionKind::Lz4 => lz4_flex::block::compress(bytes),
        CompressionKind::Zstd => zstd::encode_all(bytes, 1).unwrap(),
        other => panic!("no encoder for {other:?}"),
    };
    framed(&block)
}

fn compressed_tail(kind: CompressionKind, metadata: &[u8], footer: &[u8]) -> Vec<u8> {
    let postscript = proto::PostScript {
        compression: Some(kind.into()),
        compression_block_size: Some(256 * 1024),
        magic: Some("ORC".to_string()),
        ..Default::default()
    };
    with_tail(
        b"ORC".to_vec(),
        &compress(kind, metadata),
        &compress(kind, footer),
        postscript,
    )
}

const CODECS: [CompressionKind; 4] = [
    CompressionKind::Zlib,
    CompressionKind::Snappy,
    CompressionKind::Lz4,
    CompressionKind::Zstd,
];

#[test]
fn compressed_footer_lists_are_counted_on_the_decompressed_bytes() {
    let dir = tempfile::tempdir().unwrap();
    for kind in CODECS {
        let at = compressed_tail(kind, &[], &flood(0x22, LIMIT));
        let over = compressed_tail(kind, &[], &flood(0x22, LIMIT + 1));
        let at_error = run(dir.path(), "at.orc", &at).expect_err("tail-only file");
        assert!(
            !at_error.to_string().ends_with(OVER_LIMIT),
            "{kind:?}: {at_error}"
        );
        assert_refused(run(dir.path(), "over.orc", &over), OVER_LIMIT);
    }
}

#[test]
fn compressed_metadata_statistics_are_counted_on_the_decompressed_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let footer = [flood(0x22, 600_000), flood(0x1a, 2)].concat();
    let stripe = message(0x0a, &flood(0x0a, 600_000));
    let one = stripe.clone();
    let two = [stripe.clone(), stripe].concat();
    for kind in CODECS {
        let at = compressed_tail(kind, &one, &footer);
        let at_error = run(dir.path(), "at.orc", &at).expect_err("tail-only file");
        assert!(
            !at_error.to_string().ends_with(OVER_LIMIT),
            "{kind:?}: {at_error}"
        );
        assert_refused(
            run(
                dir.path(),
                "over.orc",
                &compressed_tail(kind, &two, &footer),
            ),
            OVER_LIMIT,
        );
    }
}

#[cfg(unix)]
fn assert_child_survives(test: &str) {
    use std::process::{Command, Stdio};
    let cap = if cfg!(target_os = "linux") {
        "ulimit -v 1572864 && "
    } else {
        ""
    };
    let output = Command::new("sh")
        .arg("-c")
        .arg(format!(r#"{cap}exec "$0" "$1" --nocapture"#))
        .arg(std::env::current_exe().unwrap())
        .arg(test)
        .env("IQLEB_ORC_FLOOD_CHILD", "1")
        .stdin(Stdio::null())
        .output()
        .expect("spawn the bounded child");
    assert!(
        output.status.success(),
        "{test}: {:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

fn in_flood_child() -> bool {
    std::env::var_os("IQLEB_ORC_FLOOD_CHILD").is_some()
}

const FLOOD_ENTRIES: usize = 8_000_000;

#[cfg(unix)]
#[test]
fn a_footer_statistics_flood_is_refused_under_an_address_space_bound() {
    assert_child_survives("footer_statistics_flood_child");
}

#[cfg(unix)]
#[test]
fn a_metadata_statistics_flood_is_refused_under_an_address_space_bound() {
    assert_child_survives("metadata_statistics_flood_child");
}

#[test]
fn footer_statistics_flood_child() {
    if !in_flood_child() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let parts = parts();
    let bytes = with_footer_tail(&parts, &flood(0x3a, FLOOD_ENTRIES));
    assert_refused(run(dir.path(), "flood.orc", &bytes), OVER_LIMIT);
}

#[test]
fn metadata_statistics_flood_child() {
    if !in_flood_child() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let parts = parts();
    let parts = full_statistics(&parts);
    let bytes = with_first_stripe_tail(&parts, &flood(0x0a, FLOOD_ENTRIES));
    assert_refused(run(dir.path(), "flood.orc", &bytes), DAMAGED);
}
