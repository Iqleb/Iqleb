use crate::common;

use crate::batch_support::CSV;
use common::{iqleb, run_in, stderr_of, stdout_of, write_file};
use std::path::PathBuf;

#[test]
fn expands_quoted_glob_patterns() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "b.csv", CSV);
    write_file(dir.path(), "ignore.txt.bak", "not matched");

    let output = run_in(dir.path(), &["convert", "*.csv"]);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(dir.path().join("a.parquet").is_file());
    assert!(dir.path().join("b.parquet").is_file());
    assert!(stdout_of(&output).contains("2 files converted"));
}

#[test]
fn quoted_globs_skip_dot_names_unless_the_pattern_spells_the_dot() {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in [
        "data.csv",
        "._data.csv",
        ".hidden.csv",
        "sub/.git/x.csv",
        "sub/x/y.csv",
    ] {
        std::fs::create_dir_all(dir.path().join(name).parent().unwrap()).unwrap();
        write_file(dir.path(), name, CSV);
    }

    for (pattern, expected) in [
        ("*.csv", vec!["data.csv"]),
        ("./*.csv", vec!["data.csv"]),
        (".*.csv", vec!["._data.csv", ".hidden.csv"]),
        ("sub/**/*.csv", vec!["sub/x/y.csv"]),
        ("sub/.git/*.csv", vec!["sub/.git/x.csv"]),
    ] {
        let output = iqleb()
            .current_dir(dir.path())
            .args(["convert", "--overwrite", "--json", "--to", "json", pattern])
            .output()
            .expect("run iqleb");

        assert!(output.status.success(), "{pattern}: {}", stderr_of(&output));
        let summary: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let mut inputs: Vec<PathBuf> = summary["results"]
            .as_array()
            .expect("results array")
            .iter()
            .map(|result| PathBuf::from(result["input"].as_str().unwrap()))
            .collect();
        inputs.sort();
        let expected: Vec<PathBuf> = expected.into_iter().map(PathBuf::from).collect();
        assert_eq!(inputs, expected, "{pattern}");
    }
}

#[test]
fn quoted_globs_match_letter_case_as_the_platform_shell_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("up")).unwrap();
    for name in ["a.csv", "B.CSV", "c.Csv", "up/DATA.CSV"] {
        write_file(dir.path(), name, CSV);
    }

    for (pattern, windows, elsewhere) in [
        ("*.csv", vec!["B.CSV", "a.csv", "c.Csv"], vec!["a.csv"]),
        ("up/*.csv", vec!["up/DATA.CSV"], vec![]),
    ] {
        let output = run_in(dir.path(), &["convert", "--json", "--to", "tsv", pattern]);

        let expected = if cfg!(windows) { windows } else { elsewhere };
        if expected.is_empty() {
            let stderr = stderr_of(&output);
            assert!(stderr.contains("No files match"), "{pattern}: {stderr}");
            continue;
        }
        assert!(output.status.success(), "{pattern}: {}", stderr_of(&output));
        let summary: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let mut inputs: Vec<PathBuf> = summary["results"]
            .as_array()
            .expect("results array")
            .iter()
            .map(|result| PathBuf::from(result["input"].as_str().unwrap()))
            .collect();
        inputs.sort();
        let expected: Vec<PathBuf> = expected.into_iter().map(PathBuf::from).collect();
        assert_eq!(inputs, expected, "{pattern}");
    }
}

#[test]
fn duplicate_arguments_convert_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "b.csv", CSV);

    let output = iqleb()
        .current_dir(dir.path())
        .arg("convert")
        .arg(&a)
        .arg("*.csv")
        .output()
        .expect("run iqleb");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(stdout_of(&output).contains("2 files converted"));
}

#[cfg(unix)]
#[test]
fn one_file_named_through_a_symlink_converts_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let real = dir.path().join("real");
    std::fs::create_dir(&real).expect("create dir");
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");

    write_file(&real, "a.csv", CSV);

    let output = common::run_on_two(&["convert"], real.join("a.csv"), link.join("a.csv"));

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        !stdout.contains("2 files converted"),
        "one file behind two names must not convert twice: {stdout}"
    );
    assert!(
        stdout.contains("a.csv") && stdout.contains("a.parquet"),
        "the one conversion should still be reported: {stdout}"
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_and_its_target_each_get_an_output() {
    for names in [
        ["data-2026.csv", "latest.csv"],
        ["latest.csv", "data-2026.csv"],
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        write_file(dir.path(), "data-2026.csv", CSV);
        std::os::unix::fs::symlink("data-2026.csv", dir.path().join("latest.csv"))
            .expect("symlink");

        let output = iqleb()
            .current_dir(dir.path())
            .arg("convert")
            .args(names)
            .args(["--to", "json", "--json"])
            .output()
            .expect("run iqleb");

        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        assert!(
            stdout_of(&output).contains("\"total\": 2"),
            "{}",
            stdout_of(&output)
        );
        assert!(dir.path().join("data-2026.json").is_file());
        assert!(dir.path().join("latest.json").is_file());
    }
}
