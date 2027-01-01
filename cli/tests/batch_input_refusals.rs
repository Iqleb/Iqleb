use crate::common::{run_in, stderr_of, stdout_of, write_file};
use std::path::Path;

fn write_png(dir: &Path, name: &str) {
    let mut bytes = Vec::new();
    image::DynamicImage::new_rgb8(2, 2)
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    write_file(dir, name, bytes);
}

const NEW_HINT: &str =
    "Choose another format with --to, or give --output-dir to write it into another folder.";

#[test]
fn a_directory_among_the_inputs_fails_alone() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ok.csv", "a\n1\n");
    std::fs::create_dir(dir.path().join("dir.csv")).unwrap();

    let out = run_in(dir.path(), &["convert", "ok.csv", "dir.csv"]);

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(dir.path().join("ok.parquet").is_file(), "{stderr}");
    assert!(stderr.contains("'dir.csv' is a directory"), "{stderr}");
    assert!(stderr.contains("1 of 2 conversions failed."), "{stderr}");
}

#[test]
fn a_directory_among_the_inputs_is_a_failed_entry_under_json() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ok.csv", "a\n1\n");
    std::fs::create_dir(dir.path().join("dir.csv")).unwrap();

    let out = run_in(dir.path(), &["convert", "ok.csv", "dir.csv", "--json"]);

    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let json: serde_json::Value = serde_json::from_str(&stdout_of(&out)).unwrap();
    assert_eq!(json["total"], 2);
    assert_eq!(json["converted"], 1);
    assert_eq!(json["failed"], 1);
    assert_eq!(json["results"][1]["input"], "dir.csv");
    assert_eq!(json["results"][1]["status"], "failed");
}

#[test]
fn a_lone_directory_still_suggests_a_glob() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dir")).unwrap();

    let out = run_in(dir.path(), &["convert", "dir", "--to", "json"]);

    assert_eq!(out.status.code(), Some(1));
    assert!(stderr_of(&out).contains("a glob such as 'dir/*.csv'"));
}

#[cfg(unix)]
#[test]
fn a_quoted_glob_reports_a_dangling_symlink_as_failed() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ok.csv", "a\n1\n");
    std::os::unix::fs::symlink("missing.csv", dir.path().join("dang.csv")).unwrap();

    let out = run_in(dir.path(), &["convert", "*.csv"]);

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(dir.path().join("ok.parquet").is_file(), "{stderr}");
    assert!(stderr.contains("Could not read 'dang.csv'"), "{stderr}");
    assert!(stderr.contains("1 of 2 conversions failed."), "{stderr}");
}

#[test]
fn a_quoted_glob_still_skips_directories() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ok.csv", "a\n1\n");
    std::fs::create_dir(dir.path().join("dir.csv")).unwrap();

    let out = run_in(dir.path(), &["convert", "*.csv"]);

    assert!(out.status.success(), "{}", stderr_of(&out));
}

#[test]
fn a_batch_png_refusal_without_output_dir_does_not_name_it() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a\n1\n");
    write_png(dir.path(), "i.png");

    let out = run_in(dir.path(), &["convert", "a.csv", "i.png"]);

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(
        !stderr.contains("Pick a different --output-dir"),
        "{stderr}"
    );
    assert!(stderr.contains(NEW_HINT), "{stderr}");
}

#[test]
fn a_batch_png_refusal_without_output_dir_matches_under_json() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a\n1\n");
    write_png(dir.path(), "i.png");

    let out = run_in(dir.path(), &["convert", "a.csv", "i.png", "--json"]);

    let json: serde_json::Value = serde_json::from_str(&stdout_of(&out)).unwrap();
    let error = json["results"][1]["error"].as_str().unwrap();
    assert!(error.ends_with(NEW_HINT), "{error}");
}

#[cfg(unix)]
#[test]
fn a_quoted_glob_still_skips_a_link_to_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ok.csv", "a\n1\n");
    std::fs::create_dir(dir.path().join("real")).unwrap();
    std::os::unix::fs::symlink("real", dir.path().join("folder.csv")).unwrap();

    let out = run_in(dir.path(), &["convert", "*.csv"]);

    assert!(out.status.success(), "{}", stderr_of(&out));
}
