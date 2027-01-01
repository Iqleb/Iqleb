use std::path::{Path, PathBuf};

use super::archive_routes::{json, tar_with};
use crate::common::{core_fixture, formats_json, run_on, run_with_stdin, stderr_of};
use serde_json::Value;

const CODECS: [(&str, &str, &str, &str); 4] = [
    ("zst", "zst", "zstd", "Zstandard file"),
    ("xz", "xz", "xz", "XZ file"),
    ("bz2", "bz2", "bzip2", "BZIP2 file"),
    ("lz4", "lz4", "lz4", "LZ4 file"),
];

fn fixture(name: &str) -> PathBuf {
    core_fixture("codecs").join(name)
}

fn staged(dir: &Path, fixture_name: &str, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fixture(fixture_name), &path).unwrap();
    path
}

fn inspect(path: &Path) -> String {
    let output = run_on(&["inspect"], path);
    assert!(output.status.success(), "{}", stderr_of(&output));
    String::from_utf8(output.stdout).unwrap()
}

fn outputs(value: &Value, format: &str) -> Vec<String> {
    value["formats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["canonicalFormat"] == format)
        .unwrap_or_else(|| panic!("{format} is listed"))["allowedOutputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|token| token.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn each_compressed_file_converts_to_zip_and_tar_and_back() {
    for (extension, token, _, _) in CODECS {
        let dir = tempfile::tempdir().unwrap();
        let input = staged(
            dir.path(),
            &format!("data.csv.{extension}"),
            &format!("data.csv.{extension}"),
        );
        let (ok, value) = json(&["convert", "--to", "zip"], &input);
        assert!(ok, "{extension}: {value}");
        let result = &value["results"][0];
        let stem = if extension == "lz4" {
            "data.csv"
        } else {
            "data"
        };
        let zip = dir.path().join(format!("{stem}.zip"));
        assert_eq!(result["output"], zip.display().to_string());
        assert!(result.get("rows").is_none(), "{result}");
        let (ok, value) = json(&["convert", "--to", "tar"], &input);
        assert!(ok, "{extension}: {value}");

        std::fs::remove_file(&input).unwrap();
        let (ok, value) = json(&["convert", "--to", token], &zip);
        assert!(ok, "{token}: {value}");
        assert_eq!(
            value["results"][0]["output"],
            dir.path()
                .join(format!("{stem}.{extension}"))
                .display()
                .to_string()
        );
    }
}

#[test]
fn tabular_targets_keep_decompressing_a_csv_in_a_text_wrapper() {
    for extension in ["zst", "xz", "bz2"] {
        let dir = tempfile::tempdir().unwrap();
        let input = staged(
            dir.path(),
            &format!("data.csv.{extension}"),
            &format!("data.csv.{extension}"),
        );
        let output = run_on(&["convert", "--to", "parquet"], &input);
        assert!(output.status.success(), "{}", stderr_of(&output));
        assert!(dir.path().join("data.parquet").is_file());
        assert!(!dir.path().join("data.zip").exists());
    }
}

#[test]
fn compressed_tars_convert_by_token_and_by_default() {
    for (name, token) in [
        ("tree.tar.zst", "tar.zst"),
        ("tree.tar.xz", "tar.xz"),
        ("tree.tar.bz2", "tar.bz2"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = staged(dir.path(), name, name);
        let (ok, value) = json(&["convert"], &input);
        assert!(ok, "{name}: {value}");
        assert_eq!(
            value["results"][0]["output"],
            dir.path().join("tree.zip").display().to_string()
        );
        let plain = tar_with(dir.path(), "plain.tar", &[("a.txt", b"alpha")]);
        let (ok, value) = json(&["convert", "--to", token], &plain);
        assert!(ok, "{token}: {value}");
    }
}

#[test]
fn archive_level_follows_each_format() {
    let dir = tempfile::tempdir().unwrap();
    let plain = tar_with(dir.path(), "one.tar", &[("a.txt", b"alpha alpha alpha")]);
    for (to, level, accepted) in [
        ("zst", "19", true),
        ("zst", "0", false),
        ("xz", "9", true),
        ("bz2", "1", true),
        ("bz2", "0", false),
        ("lz4", "3", false),
        ("tar.zst", "19", true),
        ("tar.xz", "0", true),
        ("tar.bz2", "9", true),
    ] {
        let (ok, value) = json(
            &[
                "convert",
                "--overwrite",
                "--to",
                to,
                "--archive-level",
                level,
            ],
            &plain,
        );
        assert_eq!(ok, accepted, "{to} {level}: {value}");
        if !accepted {
            assert_eq!(value["results"][0]["errorKind"], "archive-refused");
        }
    }
}

#[test]
fn a_damaged_stream_is_refused_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    for (extension, ..) in CODECS {
        let input = staged(
            dir.path(),
            &format!("data.csv.{extension}"),
            &format!("cut.{extension}"),
        );
        let bytes = std::fs::read(&input).unwrap();
        std::fs::write(&input, &bytes[..bytes.len() - 30]).unwrap();
        let output = run_on(&["convert", "--to", "zip"], &input);
        assert!(!output.status.success(), "{extension}");
        assert!(!dir.path().join("cut.zip").exists(), "{extension}");
    }
}

#[test]
fn inspect_reports_one_file_and_formats_lists_exactly_the_new_routes() {
    let dir = tempfile::tempdir().unwrap();
    for (extension, _, _, label) in CODECS {
        let name = format!("payload.{extension}");
        let input = staged(dir.path(), &format!("data.csv.{extension}"), &name);
        let text = inspect(&input);
        assert!(text.contains(&format!("format:  {label}")), "{text}");
        assert!(text.contains("entries: 1 (1 files"), "{text}");
        assert!(text.contains("top:     payload"), "{text}");
    }

    let value = formats_json();
    for (_, _, canonical, _) in CODECS {
        assert_eq!(
            outputs(&value, canonical),
            ["zip", "tar", "7z"],
            "{canonical}"
        );
    }
    let every_tar = ["zip", "tar", "tar.gz", "tar.zst", "tar.xz", "tar.bz2", "7z"];
    for canonical in ["targz", "tarzst", "tarxz", "tarbz2"] {
        assert_eq!(outputs(&value, canonical), every_tar, "{canonical}");
    }
    for single in ["gz", "zst", "xz", "bz2", "lz4"] {
        assert!(
            outputs(&value, "zip").contains(&single.to_string()),
            "{single}"
        );
        assert!(
            outputs(&value, "tar").contains(&single.to_string()),
            "{single}"
        );
        assert!(
            !outputs(&value, "targz").contains(&single.to_string()),
            "{single}"
        );
    }
}

#[test]
fn an_lz4_file_on_standard_input_gives_the_same_archive_on_every_run() {
    let dir = tempfile::tempdir().unwrap();
    let source = std::fs::read(fixture("data.csv.lz4")).unwrap();
    let archives = ["a.zip", "b.zip"].map(|name| {
        let archive = dir.path().join(name);
        let path = archive.to_str().unwrap();
        let output = run_with_stdin(&["convert", "-", "--from", "lz4", "-o", path], &source);
        assert!(output.status.success(), "{}", stderr_of(&output));
        archive
    });
    let listing = inspect(&archives[0]);
    assert!(!listing.contains("iqleb-stdin"), "{listing}");
    assert!(std::fs::read(&archives[0]).unwrap() == std::fs::read(&archives[1]).unwrap());
}
