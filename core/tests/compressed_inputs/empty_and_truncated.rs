use super::support::*;
use crate::common;
use crate::common::options::options_for;
use std::path::Path;

const ALL_CODECS: [(&str, Encoder); 5] = [
    ("gz", gzip_bytes),
    ("bz2", bzip2_bytes),
    ("xz", xz_bytes),
    ("lzma", lzma_bytes),
    ("zst", zstd_bytes),
];

const INNER_NAMES: [&str; 3] = ["csv", "json", "jsonl"];

fn convert_to_csv_or_jsonl(input: &Path) -> iqleb_core::IqlebError {
    let to = if input.to_string_lossy().contains(".jsonl") {
        iqleb_core::OutputFormat::Csv
    } else {
        iqleb_core::OutputFormat::Jsonl
    };
    let out = input.with_extension("out");
    let opts = options_for(to);
    let error = iqleb_core::convert(input, &out, &opts, |_| {}).unwrap_err();
    assert!(!out.exists(), "{}", out.display());
    error
}

fn refusal_text(error: &iqleb_core::IqlebError, name: &str) -> String {
    format!("{error}").replace(name, "NAME")
}

#[test]
fn a_zero_byte_compressed_input_is_refused_like_its_unwrapped_counterpart() {
    let dir = tempfile::tempdir().unwrap();
    for inner in INNER_NAMES {
        let plain = common::write_file(dir.path(), &format!("empty.{inner}"), Vec::new());
        let expected = convert_to_csv_or_jsonl(&plain);
        assert_eq!(expected.kind(), "empty-input");
        for (ext, _) in ALL_CODECS {
            let name = format!("empty.{inner}.{ext}");
            let path = common::write_file(dir.path(), &name, Vec::new());
            let convert = convert_to_csv_or_jsonl(&path);
            assert_eq!(convert.kind(), "empty-input", "{name}: {convert}");
            assert_eq!(
                refusal_text(&convert, &name),
                refusal_text(&expected, &format!("empty.{inner}")),
                "{name}"
            );
            let inspect = iqleb_core::inspect(&path, None).unwrap_err();
            assert_eq!(inspect.kind(), "empty-input", "{name}: {inspect}");
            assert_eq!(inspect.to_string(), convert.to_string(), "{name}");
        }
    }
}

#[test]
fn a_stream_cut_short_at_any_byte_keeps_the_truncation_message() {
    let dir = tempfile::tempdir().unwrap();
    for (ext, encode) in ALL_CODECS {
        let stream = encode(CSV.as_bytes());
        for keep in 1..stream.len() {
            let name = format!("cut-{keep}.csv.{ext}");
            let path = common::write_file(dir.path(), &name, &stream[..keep]);
            let convert = convert_to_csv_or_jsonl(&path);
            assert_eq!(convert.kind(), "invalid-data", "{ext} {keep}: {convert}");
            let inspect = iqleb_core::inspect(&path, None).unwrap_err();
            assert_eq!(inspect.to_string(), convert.to_string(), "{ext} {keep}");
        }
    }
}

#[test]
fn a_valid_stream_holding_no_bytes_is_refused_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    for (ext, encode) in ALL_CODECS {
        let name = format!("holds.csv.{ext}");
        let path = common::write_file(dir.path(), &name, encode(b""));
        let convert = convert_to_csv_or_jsonl(&path);
        assert_eq!(convert.kind(), "empty-input", "{ext}: {convert}");
        assert!(
            convert.to_string().contains("contains no data to convert"),
            "{ext}: {convert}"
        );
    }
}
