use crate::common;

use common::{iqleb, stderr_of, write_file};
use std::path::Path;
use std::process::Output;

fn folder(dir: &Path, name: &str, file: &str) {
    std::fs::create_dir_all(dir.join(name)).unwrap();
    write_file(&dir.join(name), file, "id\n1\n");
}

fn to_json(dir: &Path, args: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .args(["convert", "--to", "json"])
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn a_real_folder_with_brackets_wins_over_the_folder_its_name_would_match() {
    let dir = tempfile::tempdir().unwrap();
    folder(dir.path(), "sales[1]", "a.csv");
    folder(dir.path(), "sales1", "b.csv");
    for pattern in ["sales[1]/*.csv", "./sales[1]/**/*.csv"] {
        let output = to_json(dir.path(), &[pattern]);
        assert!(output.status.success(), "{pattern}: {}", stderr_of(&output));
        assert!(dir.path().join("sales[1]/a.json").exists(), "{pattern}");
        assert!(!dir.path().join("sales1/b.json").exists(), "{pattern}");
        std::fs::remove_file(dir.path().join("sales[1]/a.json")).unwrap();
    }
}

#[test]
fn a_real_folder_whose_brackets_match_nothing_is_found() {
    let dir = tempfile::tempdir().unwrap();
    folder(dir.path(), "d [2024]/in [x]", "z.csv");
    let pattern = dir.path().join("d [2024]/in [x]/*.csv");
    let output = to_json(dir.path(), &[pattern.to_str().unwrap()]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("d [2024]/in [x]/z.json").exists());
}

#[test]
fn brackets_stay_a_wildcard_when_no_such_folder_exists() {
    let dir = tempfile::tempdir().unwrap();
    folder(dir.path(), "sales1", "b.csv");
    let output = to_json(dir.path(), &["sales[12]/*.csv"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("sales1/b.json").exists());
}

#[test]
fn an_output_folder_inside_a_bracket_folder_is_left_out_of_its_glob() {
    let dir = tempfile::tempdir().unwrap();
    folder(dir.path(), "sales[1]", "a.csv");
    folder(dir.path(), "sales[1]/out", "old.csv");
    let output = to_json(
        dir.path(),
        &["sales[1]/**/*.csv", "--output-dir", "sales[1]/out"],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("Left out 1 file(s)"),
        "{}",
        stderr_of(&output)
    );
    assert!(!dir.path().join("sales[1]/out/old.json").exists());
}
