use crate::batch_support::CSV;
use crate::common::{convert_in, iqleb, run_in, run_on_two, stderr_of, write_file};

#[test]
fn output_dir_writes_every_output_into_the_given_directory() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let b = write_file(dir.path(), "b.csv", CSV);
    let out = dir.path().join("out");

    let output = iqleb()
        .args(["convert", "--output-dir"])
        .arg(&out)
        .args([&a, &b])
        .output()
        .expect("run iqleb");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(out.join("a.parquet").is_file());
    assert!(out.join("b.parquet").is_file());
    assert!(!dir.path().join("a.parquet").exists());
    assert!(!dir.path().join("b.parquet").exists());
}

#[test]
fn output_dir_is_not_created_when_glob_matches_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("nested").join("out");
    let pattern = dir.path().join("nonexistent_*.csv");

    let output = run_on_two(&["convert", "--output-dir"], &out, &pattern);

    assert!(!output.status.success());
    assert!(!dir.path().join("nested").exists());
}

#[test]
fn output_dir_conflicts_with_output_flag() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);

    let output = iqleb()
        .arg("convert")
        .arg(&a)
        .arg("-o")
        .arg(dir.path().join("a.parquet"))
        .arg("--output-dir")
        .arg(dir.path().join("out"))
        .output()
        .expect("run iqleb");

    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("cannot be used with"),
        "stderr: {}",
        stderr_of(&output)
    );
}

#[test]
fn output_dir_is_not_created_for_an_unrecognized_input_extension() {
    let dir = tempfile::tempdir().expect("tempdir");
    let unknown = write_file(dir.path(), "data.bak", CSV);
    let out = dir.path().join("nested").join("out");

    let output = run_on_two(&["convert", "--output-dir"], &out, &unknown);

    assert!(!output.status.success());
    assert!(!dir.path().join("nested").exists());
}

#[test]
fn output_dir_is_not_created_when_verify_rejects_a_non_tabular_input() {
    let dir = tempfile::tempdir().expect("tempdir");
    let csv = write_file(dir.path(), "data.csv", CSV);
    let note = write_file(dir.path(), "note.html", "<p>Note</p>");
    let out = dir.path().join("nested").join("out");

    for inputs in [vec![note.clone()], vec![csv, note]] {
        let output = iqleb()
            .args(["convert", "--verify", "--output-dir"])
            .arg(&out)
            .args(&inputs)
            .output()
            .unwrap();

        assert!(!output.status.success());
        assert!(
            stderr_of(&output).contains("holds document content"),
            "{}",
            stderr_of(&output)
        );
        assert!(!dir.path().join("nested").exists());
    }
}

#[test]
fn output_dir_is_not_created_for_a_refused_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["s1", "s2", "root"] {
        std::fs::create_dir(root.join(folder)).unwrap();
    }
    write_file(root, "s1/d.csv", "a\n1\n");
    write_file(root, "s2/d.csv", "a\n2\n");
    write_file(root, "x.csv", "a\n1\n");
    for (args, output_dir, expected) in [
        (
            &["s1/d.csv", "s2/d.csv", "--to", "json"][..],
            "out",
            "would both write",
        ),
        (
            &["missing.csv", "--to", "json"],
            "deep/er/out",
            "Could not read",
        ),
        (
            &["x.csv", "--to", "parquet", "--row-group-size", "5"],
            "out",
            "--row-group-size must be",
        ),
        (
            &["x.csv", "--to", "json", "--sheet", "3"],
            "out",
            "selector only applies",
        ),
        (
            &["x.csv", "--to", "json", "--source-root", "root"],
            "out",
            "outside --source-root",
        ),
        (&["missing.csv", "--json", "--to", "json"], "out", ""),
    ] {
        let output = convert_in(root, &[args, &["--output-dir", output_dir]].concat());
        let stderr = stderr_of(&output);
        assert!(!output.status.success(), "{args:?}");
        assert!(stderr.contains(expected), "{args:?}: {stderr}");
        assert!(!root.join("out").exists(), "{args:?}");
        assert!(!root.join("deep").exists(), "{args:?}");
    }
}

#[test]
fn successful_run_creates_missing_output_dir_with_parents() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "x.csv", CSV);
    let output = run_in(
        dir.path(),
        &["convert", "x.csv", "--to", "json", "--output-dir", "a/b/c"],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("a/b/c/x.json").is_file());
}

#[test]
fn partially_failing_batch_creates_output_dir() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "x.csv", CSV);
    let output = run_in(
        dir.path(),
        &[
            "convert",
            "x.csv",
            "missing.csv",
            "--to",
            "json",
            "--output-dir",
            "a/out",
        ],
    );
    assert!(!output.status.success());
    assert!(dir.path().join("a/out/x.json").is_file());
}

#[test]
fn json_run_creates_output_dir_on_success() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "x.csv", CSV);
    let output = run_in(
        dir.path(),
        &[
            "convert",
            "x.csv",
            "--json",
            "--to",
            "json",
            "--output-dir",
            "out",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("out/x.json").is_file());
}

#[test]
fn source_root_run_creates_mirrored_folders_under_a_new_output_dir() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/2025")).unwrap();
    std::fs::create_dir_all(dir.path().join("src/2026")).unwrap();
    write_file(dir.path(), "src/2025/x.csv", CSV);
    write_file(dir.path(), "src/2026/x.csv", CSV);
    let output = run_in(
        dir.path(),
        &[
            "convert",
            "src/2025/x.csv",
            "src/2026/x.csv",
            "--to",
            "json",
            "--source-root",
            "src",
            "--output-dir",
            "o/out",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("o/out/2025/x.json").is_file());
    assert!(dir.path().join("o/out/2026/x.json").is_file());
}

#[test]
fn stdout_run_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "x.csv", CSV);
    let output = run_in(
        dir.path(),
        &["convert", "x.csv", "--to", "jsonl", "-o", "-"],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
