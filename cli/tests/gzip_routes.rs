use std::path::{Path, PathBuf};

use super::archive_routes::{json, tar_with};
use crate::common::{core_fixture, iqleb, stderr_of};
use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    core_fixture("gzip").join(name)
}

fn staged(dir: &Path, fixture_name: &str, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fixture(fixture_name), &path).unwrap();
    path
}

fn top_level(path: &Path) -> String {
    let output = iqleb().arg("inspect").arg(path).output().unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("top:     "))
        .unwrap()
        .to_string()
}

#[test]
fn a_gz_converts_to_zip_and_tar_with_default_names_and_no_row_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-named.csv.gz", "data.csv.gz");
    let (ok, value) = json(&["convert", "--to", "zip"], &input);
    assert!(ok, "{value}");
    let result = &value["results"][0];
    assert_eq!(
        result["output"],
        dir.path().join("data.zip").display().to_string()
    );
    assert!(result.get("rows").is_none(), "{result}");
    assert_eq!(top_level(&dir.path().join("data.zip")), "data.csv");

    let (ok, value) = json(&["convert", "--to", "tar"], &input);
    assert!(ok, "{value}");
    assert_eq!(
        value["results"][0]["output"],
        dir.path().join("data.tar").display().to_string()
    );
}

#[test]
fn a_zip_converts_to_gz_with_the_token_gz() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-anonymous.gz", "report.gz");
    json(&["convert", "--to", "zip"], &input);
    let zip = dir.path().join("report.zip");
    std::fs::remove_file(&input).unwrap();
    let (ok, value) = json(&["convert", "--to", "gz"], &zip);
    assert!(ok, "{value}");
    assert_eq!(value["results"][0]["output"], input.display().to_string());
    assert!(input.is_file());
}

#[test]
fn tabular_targets_keep_decompressing_a_csv_gz() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-named.csv.gz", "data.csv.gz");
    let output = iqleb()
        .args(["convert", "--to", "parquet"])
        .arg(&input)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("data.parquet").is_file());
    assert!(!dir.path().join("data.zip").exists());
}

#[test]
fn an_archive_with_two_files_to_gz_points_to_tar_gz() {
    let dir = tempfile::tempdir().unwrap();
    let input = tar_with(
        dir.path(),
        "two.tar",
        &[("a.txt", b"alpha"), ("b.txt", b"beta")],
    );
    let (ok, value) = json(&["convert", "--to", "gz"], &input);
    assert!(!ok);
    let result = &value["results"][0];
    assert_eq!(result["errorKind"], "archive-refused");
    assert_eq!(result["errorFields"]["refusal"], "archive-single-entry");
    assert!(
        result["error"].as_str().unwrap().contains("tar.gz"),
        "{result}"
    );
    assert!(!dir.path().join("two.gz").exists());
}

#[test]
fn a_gz_to_a_table_format_is_unsupported_unless_the_name_names_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-blob.bin.gz", "blob.bin.gz");
    let (ok, value) = json(&["convert", "--to", "csv"], &input);
    assert!(!ok);
    assert_eq!(value["results"][0]["errorKind"], "unsupported-conversion");
}

#[test]
fn a_damaged_gz_is_refused_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-anonymous.gz", "cut.gz");
    let bytes = std::fs::read(&input).unwrap();
    std::fs::write(&input, &bytes[..bytes.len() - 30]).unwrap();
    let output = iqleb()
        .args(["convert", "--to", "zip"])
        .arg(&input)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("cut short"),
        "{}",
        stderr_of(&output)
    );
    assert!(!dir.path().join("cut.zip").exists());
}

#[test]
fn inspect_reports_one_file_and_formats_lists_exactly_the_gzip_routes() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-blob.bin.gz", "blob.bin.gz");
    let output = iqleb().arg("inspect").arg(&input).output().unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("format:  GZIP file"), "{text}");
    assert!(text.contains("entries: 1 (1 files"), "{text}");
    assert!(text.contains("top:     blob.bin"), "{text}");

    let output = iqleb().args(["formats", "--json"]).output().unwrap();
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    let outputs = |format: &str| -> Vec<String> {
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
    };
    assert_eq!(outputs("gzip"), ["zip", "tar", "7z"]);
    assert!(outputs("zip").contains(&"gz".to_string()));
    assert!(outputs("tar").contains(&"gz".to_string()));
    assert!(!outputs("targz").contains(&"gz".to_string()));
}
