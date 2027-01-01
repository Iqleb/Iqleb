use crate::common;

use common::{iqleb, stderr_of, write_file};
use std::path::{Path, PathBuf};
use std::process::Output;

fn work_folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let verbatim = std::fs::canonicalize(dir.path()).unwrap();
    assert!(verbatim.to_str().unwrap().starts_with(r"\\?\"));
    (dir, verbatim)
}

fn folder(dir: &Path, name: &str, file: &str) {
    std::fs::create_dir_all(dir.join(name)).unwrap();
    write_file(&dir.join(name), file, "id\n1\n");
}

fn typed(folder: &Path, pattern: &str) -> PathBuf {
    format!(r"{}\{pattern}", folder.display()).into()
}

fn to_json(dir: &Path, input: &Path, args: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .args(["convert", "--to", "json"])
        .arg(input)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn a_real_folder_with_brackets_is_literal_after_the_verbatim_prefix() {
    let (dir, verbatim) = work_folder();
    folder(dir.path(), "s[1]", "a.csv");
    folder(dir.path(), "s1", "b.csv");
    for pattern in [r"s[1]\*.csv", "s[1]/*.csv"] {
        let output = to_json(dir.path(), &typed(&verbatim, pattern), &[]);
        assert!(output.status.success(), "{pattern}: {}", stderr_of(&output));
        assert!(!dir.path().join("s1/b.json").exists(), "{pattern}");
        std::fs::remove_file(dir.path().join("s[1]/a.json")).unwrap();
    }
}

#[test]
fn a_question_mark_after_the_verbatim_prefix_is_still_a_wildcard() {
    let (dir, verbatim) = work_folder();
    folder(dir.path(), "s1", "b.csv");
    folder(dir.path(), "s22", "c.csv");
    let output = to_json(dir.path(), &verbatim.join(r"s?\*.csv"), &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("s1/b.json").exists());
    assert!(!dir.path().join("s22/c.json").exists());
}

#[test]
fn files_already_in_the_output_folder_are_left_out_of_a_verbatim_glob() {
    let (dir, verbatim) = work_folder();
    folder(dir.path(), "in", "a.csv");
    folder(dir.path(), "in/out", "old.csv");
    for pattern in [r"in\**\*.csv", "in/**/*.csv"] {
        let output = to_json(
            dir.path(),
            &typed(&verbatim, pattern),
            &["--output-dir", "in/out"],
        );
        assert!(output.status.success(), "{pattern}: {}", stderr_of(&output));
        assert!(
            stderr_of(&output).contains("Left out 1 file(s)"),
            "{pattern}: {}",
            stderr_of(&output)
        );
        assert!(!dir.path().join("in/out/old.json").exists(), "{pattern}");
        std::fs::remove_file(dir.path().join("in/out/a.json")).unwrap();
    }
}

#[test]
fn a_missing_verbatim_file_is_missing_and_not_an_unmatched_pattern() {
    let (dir, verbatim) = work_folder();
    let output = to_json(dir.path(), &verbatim.join("gone.csv"), &[]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr_of(&output);
    assert!(!stderr.contains("No files match"), "{stderr}");
    assert!(stderr.contains("Could not read"), "{stderr}");
}

#[test]
fn the_glob_suggested_for_a_verbatim_folder_keeps_its_prefix() {
    let (dir, verbatim) = work_folder();
    folder(dir.path(), "s[1]", "a.csv");
    let output = to_json(dir.path(), &verbatim.join("s[1]"), &[]);
    let suggestion = format!(r"'{}\s[[]1[]]/*.csv'", verbatim.display());
    assert!(
        stderr_of(&output).contains(&suggestion),
        "{}",
        stderr_of(&output)
    );
}
