use crate::common::options::options_for;
use std::io::Write;
use std::path::{Path, PathBuf};

const FORMATS: [&str; 6] = ["csv", "tsv", "psv", "txt", "json", "jsonl"];
const CODECS: [&str; 5] = ["gz", "bz2", "xz", "lzma", "zst"];
const CUTS: [&str; 6] = ["10%", "50%", "90%", "header", "trailer", "1 byte short"];

fn rows() -> Vec<(String, String)> {
    let mut state = 4u64;
    (0..4000)
        .map(|i| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (format!("x{i}"), format!("y{}", state >> 33))
        })
        .collect()
}

fn plain(format: &str) -> Vec<u8> {
    let rows = rows();
    let delimited = |sep: char| {
        let mut text = format!("a{sep}b\n");
        for (a, b) in &rows {
            text.push_str(&format!("{a}{sep}{b}\n"));
        }
        text
    };
    match format {
        "csv" => delimited(','),
        "tsv" | "txt" => delimited('\t'),
        "psv" => delimited('|'),
        "jsonl" => rows
            .iter()
            .map(|(a, b)| format!("{{\"a\":\"{a}\",\"b\":\"{b}\"}}\n"))
            .collect(),
        "json" => format!(
            "[{}]",
            rows.iter()
                .map(|(a, b)| format!("{{\"a\":\"{a}\",\"b\":\"{b}\"}}"))
                .collect::<Vec<_>>()
                .join(",")
        ),
        other => unreachable!("{other}"),
    }
    .into_bytes()
}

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

fn cut_at(cut: &str, len: usize) -> usize {
    match cut {
        "10%" => len / 10,
        "50%" => len / 2,
        "90%" => len * 9 / 10,
        "header" => 5,
        "trailer" => len - 3,
        "1 byte short" => len - 1,
        other => unreachable!("{other}"),
    }
}

fn truncated(dir: &Path, format: &str, codec: &str, cut: &str) -> PathBuf {
    let bytes = compress(codec, &plain(format));
    let path = dir.join(format!("cut.{format}.{codec}"));
    std::fs::write(&path, &bytes[..cut_at(cut, bytes.len())]).unwrap();
    path
}

fn assert_unified(error: &iqleb_core::IqlebError, path: &Path, case: &str) {
    let message = error.to_string();
    assert_eq!(error.kind(), "invalid-data", "{case}: {message}");
    assert!(
        message.starts_with(&format!("'{}' isn't valid — expected ", path.display())),
        "{case}: {message}"
    );
    assert!(
        message.contains("damaged or cut short"),
        "{case}: {message}"
    );
    assert!(!message.contains("Csv error"), "{case}: {message}");
}

fn every_case(check: impl Fn(&Path, &str)) {
    let dir = tempfile::tempdir().unwrap();
    for format in FORMATS {
        for codec in CODECS {
            for cut in CUTS {
                let path = truncated(dir.path(), format, codec, cut);
                check(&path, &format!("{format}.{codec} cut at {cut}"));
            }
        }
    }
}

#[test]
fn converting_a_truncated_stream_reports_one_wording_and_kind() {
    let out = tempfile::tempdir().unwrap();
    every_case(|path, case| {
        let opts = options_for(iqleb_core::OutputFormat::Parquet);
        let error =
            crate::common::unqueued::convert(path, &out.path().join("o.parquet"), &opts, |_| {})
                .expect_err(case);
        assert_unified(&error, path, case);
    });
}

#[test]
fn inspecting_a_truncated_stream_reports_one_wording_and_kind() {
    every_case(|path, case| {
        let error = iqleb_core::inspect(path, None).expect_err(case);
        assert_unified(&error, path, case);
    });
}

#[test]
fn a_parse_error_in_an_intact_stream_keeps_its_own_kind() {
    let dir = tempfile::tempdir().unwrap();
    for codec in CODECS {
        let bytes = compress(codec, b"a,b\n1,2\n3\n4,5\n");
        let path = dir.path().join(format!("ragged.csv.{codec}"));
        std::fs::write(&path, bytes).unwrap();
        let opts = options_for(iqleb_core::OutputFormat::Parquet);
        let error =
            crate::common::unqueued::convert(&path, &dir.path().join("o.parquet"), &opts, |_| {})
                .expect_err(codec);
        assert_eq!(error.kind(), "read-failed", "{codec}: {error}");
        assert!(
            error
                .to_string()
                .contains("line 3 has 1 field where 2 expected"),
            "{codec}: {error}"
        );
    }
}
