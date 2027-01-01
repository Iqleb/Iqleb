use crate::common::cut_file::assert_cut_is_seen;
use crate::common::error_fields::field_in as field;
use crate::common::unqueued::convert;
use iqleb_core::{inspect, ConvertOptions, IqlebError, OutputFormat};
use std::io::Write;
use std::path::Path;

const CODECS: [&str; 5] = ["gz", "bz2", "xz", "lzma", "zst"];
const LIBRARY_TEXT: [&str; 11] = [
    "Unknown frame descriptor",
    "incomplete frame",
    "Dictionary mismatch",
    "Data corruption detected",
    "Version not supported",
    "premature eof",
    "decompression not finished",
    "lzma data error",
    "corrupt deflate stream",
    "invalid checksum",
    "Invalid checksum",
];

fn compress(codec: &str, content: &[u8]) -> Vec<u8> {
    match codec {
        "gz" => {
            let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(content).unwrap();
            enc.finish().unwrap()
        }
        "bz2" => {
            let mut enc = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
            enc.write_all(content).unwrap();
            enc.finish().unwrap()
        }
        "xz" => {
            let mut enc = liblzma::write::XzEncoder::new(Vec::new(), 6);
            enc.write_all(content).unwrap();
            enc.finish().unwrap()
        }
        "lzma" => {
            let options = liblzma::stream::LzmaOptions::new_preset(6).unwrap();
            let stream = liblzma::stream::Stream::new_lzma_encoder(&options).unwrap();
            let mut enc = liblzma::write::XzEncoder::new_stream(Vec::new(), stream);
            enc.write_all(content).unwrap();
            enc.finish().unwrap()
        }
        "zst" => zstd::stream::encode_all(content, 0).unwrap(),
        other => unreachable!("{other}"),
    }
}

fn csv_text() -> Vec<u8> {
    let mut text = String::from("a,b,c\n");
    for i in 0..120 {
        text.push_str(&format!("x{i},{},{}\n", i * 7919 % 1000, i % 13));
    }
    text.into_bytes()
}

fn refusals(dir: &Path, codec: &str, bytes: &[u8]) -> Vec<IqlebError> {
    let path = dir.join(format!("damaged.csv.{codec}"));
    std::fs::write(&path, bytes).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let converted = convert(&path, &dir.join("out.csv"), &options, |_| {});
    let inspected = inspect(&path, None);
    converted.err().into_iter().chain(inspected.err()).collect()
}

fn assert_iqleb_sentence(error: &IqlebError, what: &str) {
    let text = error.to_string();
    for library in LIBRARY_TEXT {
        assert!(!text.contains(library), "{what}: {text}");
    }
    if matches!(
        error,
        IqlebError::Io { .. } | IqlebError::InvalidData { .. }
    ) {
        assert_ne!(
            field(&error.fields(), "detailTag"),
            Some("foreign"),
            "{what}: {text}"
        );
    }
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_compressed_csv_never_get_library_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for codec in CODECS {
        let valid = compress(codec, &csv_text());
        for at in 0..valid.len() {
            for value in [0xFF, (next() & 0xFF) as u8] {
                let mut bytes = valid.clone();
                bytes[at] = value;
                for error in refusals(dir.path(), codec, &bytes) {
                    assert_iqleb_sentence(&error, &format!("{codec} byte {at} set to {value}"));
                }
            }
        }
        for length in 0..valid.len() {
            let errors = refusals(dir.path(), codec, &valid[..length]);
            assert_cut_is_seen(codec, &valid, length, !errors.is_empty());
            for error in errors {
                assert_iqleb_sentence(&error, &format!("{codec} cut at {length}"));
            }
        }
    }
}
