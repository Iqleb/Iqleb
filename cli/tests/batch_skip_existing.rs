use crate::common;

use crate::batch_support::CSV;
#[cfg(windows)]
use crate::batch_support::WINDOWS_RESERVED_OUTPUT_NAMES;
#[cfg(windows)]
use common::make_junction;
use common::{
    big_csv, iqleb, no_staging_file_remains, run_on, run_on_last, run_on_two,
    run_publishing_when_staged, stderr_of, stdout_of, until_published_first, write_file,
    LATE_WRITER,
};
#[cfg(windows)]
use std::path::PathBuf;

#[test]
fn skip_existing_leaves_an_existing_output_untouched() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let b = write_file(dir.path(), "b.csv", CSV);
    let existing = dir.path().join("a.parquet");
    std::fs::write(&existing, b"not a real parquet file").unwrap();

    let output = run_on_two(&["convert", "--skip-existing"], &a, &b);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        std::fs::read(&existing).unwrap(),
        b"not a real parquet file",
        "the existing output must not be touched"
    );
    assert!(dir.path().join("b.parquet").is_file(), "b still converts");
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("skipped: already exists"),
        "stdout: {stdout}"
    );
}

#[test]
fn summary_separates_converted_and_skipped_jobs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let b = write_file(dir.path(), "b.csv", CSV);
    let c = write_file(dir.path(), "c.csv", CSV);
    std::fs::write(dir.path().join("a.parquet"), b"sentinel").unwrap();
    std::fs::write(dir.path().join("b.parquet"), b"sentinel").unwrap();

    let output = iqleb()
        .args(["convert", "--skip-existing"])
        .args([&a, &b, &c])
        .output()
        .expect("run iqleb");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("1 file converted, 2 skipped"),
        "stdout: {stdout}"
    );
    assert!(!stdout.contains("3 files converted"), "stdout: {stdout}");
}

#[test]
fn summary_says_one_file_converted_for_a_single_source_root_input() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    write_file(dir.path(), "src/a.csv", CSV);

    let output = iqleb()
        .current_dir(dir.path())
        .args(["convert", "src/a.csv", "--output-dir", "out"])
        .args(["--source-root", "src"])
        .output()
        .expect("run iqleb");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(stdout.contains("\n1 file converted\n"), "stdout: {stdout}");
    assert!(!stdout.contains("1 files"), "stdout: {stdout}");
}

#[test]
fn summary_reports_zero_converted_when_every_job_is_skipped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let b = write_file(dir.path(), "b.csv", CSV);
    std::fs::write(dir.path().join("a.parquet"), b"sentinel").unwrap();
    std::fs::write(dir.path().join("b.parquet"), b"sentinel").unwrap();

    let output = run_on_two(&["convert", "--skip-existing"], &a, &b);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("0 files converted, 2 skipped"),
        "stdout: {stdout}"
    );
}

#[test]
fn skip_existing_applies_to_a_single_input_too() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let existing = dir.path().join("a.parquet");
    std::fs::write(&existing, b"sentinel").unwrap();

    let output = run_on(&["convert", "--skip-existing"], &a);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(std::fs::read(&existing).unwrap(), b"sentinel");
}

fn race_published_destination(
    inputs: &[&str],
    flags: &[&str],
) -> (tempfile::TempDir, std::process::Output) {
    until_published_first(|| {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = big_csv();
        let mut command = iqleb();
        command.args(["convert"]).args(flags);
        for name in inputs {
            command.arg(write_file(dir.path(), name, &data));
        }
        let destination = dir.path().join("a.parquet");
        run_publishing_when_staged(command, b"", dir.path(), &destination)
            .map(|output| (dir, output))
    })
}

#[test]
fn skip_existing_preserves_an_output_published_after_its_precheck() {
    for inputs in [&["a.csv"][..], &["a.csv", "b.csv"][..]] {
        let (dir, output) = race_published_destination(inputs, &["--skip-existing"]);

        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        assert!(
            stdout_of(&output).contains("a.parquet (skipped: already exists)"),
            "stdout: {}",
            stdout_of(&output)
        );
        assert_eq!(
            std::fs::read(dir.path().join("a.parquet")).unwrap(),
            LATE_WRITER
        );
        assert!(no_staging_file_remains(dir.path()));
    }
}

#[test]
fn skip_existing_json_reports_an_output_published_after_its_precheck_as_skipped() {
    let (dir, output) = race_published_destination(&["a.csv"], &["--json", "--skip-existing"]);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let json: serde_json::Value = serde_json::from_str(&stdout_of(&output)).expect("json report");
    assert_eq!(json["results"][0]["status"], "skipped", "{json}");
    assert_eq!(
        std::fs::read(dir.path().join("a.parquet")).unwrap(),
        LATE_WRITER
    );
}

#[test]
fn overwrite_replaces_an_output_published_during_conversion() {
    let (dir, output) = race_published_destination(&["a.csv"], &["--overwrite"]);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_ne!(
        std::fs::read(dir.path().join("a.parquet")).unwrap(),
        LATE_WRITER
    );
}

#[test]
fn trailing_separator_output_is_rejected_before_input_reading_with_json_details() {
    let dir = tempfile::tempdir().unwrap();
    #[cfg(not(windows))]
    let outputs = ["out/"];
    #[cfg(windows)]
    let outputs = ["out/", "out\\"];

    for output_arg in outputs {
        let result = iqleb()
            .current_dir(dir.path())
            .args([
                "convert",
                "--json",
                "--to",
                "jsonl",
                "--output-compression",
                "gzip",
                "-o",
                output_arg,
                "missing.csv",
            ])
            .output()
            .unwrap();

        assert!(!result.status.success());
        let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(summary["failed"], 1);
        assert_eq!(summary["results"][0]["status"], "failed");
        assert_eq!(summary["results"][0]["errorKind"], "write-failed");
        assert_eq!(
            summary["results"][0]["errorFields"]["detailTag"],
            "output-not-regular-file"
        );
        assert!(summary["results"][0]["error"]
            .as_str()
            .unwrap()
            .contains("--output-dir"));
        assert!(!dir.path().join("out").exists());
    }
}

#[test]
fn trailing_separator_with_skip_existing_preserves_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", CSV);
    let existing = write_file(dir.path(), "kept", "sentinel");
    let output = dir.path().join("kept/");

    let result = iqleb()
        .current_dir(dir.path())
        .args([
            "convert",
            "--json",
            "--to",
            "jsonl",
            "--skip-existing",
            "-o",
        ])
        .arg(output)
        .arg(input)
        .output()
        .unwrap();

    assert!(!result.status.success());
    let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(summary["results"][0]["errorKind"], "write-failed");
    assert_eq!(
        summary["results"][0]["errorFields"]["detailTag"],
        "output-not-regular-file"
    );
    assert_eq!(std::fs::read(existing).unwrap(), b"sentinel");
}

#[test]
fn existing_directory_output_recommends_output_dir() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", CSV);
    let output = dir.path().join("folder");
    std::fs::create_dir(&output).unwrap();

    let result = run_on_last(&["convert"], &input, &["--to", "jsonl", "-o"], output);

    assert!(!result.status.success());
    assert!(
        stderr_of(&result).contains("--output-dir"),
        "{}",
        stderr_of(&result)
    );
}

#[test]
fn overwrite_replaces_an_existing_output() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let existing = dir.path().join("a.parquet");
    std::fs::write(&existing, b"stale").unwrap();

    let output = run_on(&["convert", "--overwrite"], &a);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_ne!(std::fs::read(&existing).unwrap(), b"stale");
}

#[cfg(windows)]
#[test]
fn windows_skip_existing_nul_reports_a_skipped_result() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "a.csv", CSV);

    let output = iqleb()
        .current_dir(dir.path())
        .args([
            "convert",
            "--json",
            "--to",
            "jsonl",
            "--skip-existing",
            "-o",
            "NUL",
        ])
        .arg(&input)
        .output()
        .expect("run iqleb");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON");
    assert_eq!(value["total"], 1);
    assert_eq!(value["skipped"], 1);
    assert_eq!(value["results"][0]["status"], "skipped");
}

#[cfg(windows)]
#[test]
fn windows_reserved_device_names_are_refused_before_opening_the_input() {
    for name in WINDOWS_RESERVED_OUTPUT_NAMES {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing_input = dir.path().join("missing.csv");
        let output = iqleb()
            .current_dir(dir.path())
            .args(["convert", "--json", "--to", "jsonl", "-o", name])
            .arg(&missing_input)
            .output()
            .expect("run iqleb");

        assert!(!output.status.success(), "{name}");
        let value: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON");
        assert_eq!(value["failed"], 1, "{name}");
        assert_eq!(value["results"][0]["status"], "failed", "{name}");
        assert_eq!(value["results"][0]["output"], name, "{name}");
        assert_eq!(value["results"][0]["errorKind"], "write-failed", "{name}");
        assert_eq!(
            value["results"][0]["errorFields"]["detailTag"], "output-not-regular-file",
            "{name}"
        );
        assert!(
            value["results"][0]["error"]
                .as_str()
                .unwrap()
                .contains("--output-dir"),
            "{}",
            value["results"][0]["error"]
        );
    }
}

#[cfg(windows)]
#[test]
fn windows_reserved_device_error_includes_stdout_hint() {
    for name in ["PRN", "AUX", "COM1", "LPT1"] {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing_input = dir.path().join("missing.csv");
        let output = iqleb()
            .current_dir(dir.path())
            .args(["convert", "--to", "jsonl", "-o", name])
            .arg(&missing_input)
            .output()
            .expect("run iqleb");

        assert!(!output.status.success(), "{name}");
        assert!(output.stdout.is_empty(), "{}", stdout_of(&output));
        let message = stderr_of(&output);
        assert!(message.contains(name), "{message}");
        assert!(message.contains("-o -"), "{message}");
        assert!(!message.contains("Could not read"), "{message}");
    }
}

#[cfg(windows)]
#[test]
fn windows_skip_existing_reserved_device_names_skips_without_opening_the_input() {
    for name in WINDOWS_RESERVED_OUTPUT_NAMES {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing_input = dir.path().join("missing.csv");
        let output = iqleb()
            .current_dir(dir.path())
            .args([
                "convert",
                "--json",
                "--to",
                "jsonl",
                "--skip-existing",
                "-o",
                name,
            ])
            .arg(&missing_input)
            .output()
            .expect("run iqleb");

        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        let value: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON");
        assert_eq!(value["total"], 1, "{name}");
        assert_eq!(value["skipped"], 1, "{name}");
        assert_eq!(value["converted"], 0, "{name}");
        assert_eq!(value["failed"], 0, "{name}");
        assert_eq!(value["results"][0]["status"], "skipped", "{name}");
        assert_eq!(value["results"][0]["output"], name, "{name}");
        assert!(value["results"][0].get("rows").is_none(), "{name}");
    }
}

#[cfg(windows)]
#[test]
fn windows_nul_error_includes_the_stdout_hint() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "a.csv", CSV);

    let output = iqleb()
        .current_dir(dir.path())
        .args(["convert", "--to", "jsonl", "-o", "NUL"])
        .arg(&input)
        .output()
        .expect("run iqleb");

    assert!(!output.status.success());
    assert!(output.stdout.is_empty(), "{}", stdout_of(&output));
    assert!(stderr_of(&output).contains("NUL"), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("-o -"),
        "{}",
        stderr_of(&output)
    );
}

#[cfg(windows)]
#[test]
fn windows_nul_error_has_typed_json_fields() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "a.csv", CSV);

    let output = iqleb()
        .current_dir(dir.path())
        .args(["convert", "--json", "--to", "jsonl", "-o", "NUL"])
        .arg(&input)
        .output()
        .expect("run iqleb");

    assert!(!output.status.success());
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON");
    assert_eq!(value["failed"], 1);
    assert_eq!(value["results"][0]["errorKind"], "write-failed");
    assert_eq!(
        value["results"][0]["errorFields"]["detailTag"],
        "output-not-regular-file"
    );
}

#[cfg(windows)]
fn junction_skip_fixture() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let one = write_file(
        dir.path(),
        "data.csv",
        "n
111
",
    );
    let two = write_file(
        dir.path(),
        "other.csv",
        "n
222
",
    );
    let junction = dir.path().join("data.jsonl");
    let target = dir.path().join("missing-target");
    make_junction(&junction, &target);
    (dir, one, two, junction)
}

#[cfg(windows)]
#[test]
fn windows_skip_existing_skips_a_dangling_junction_destination() {
    for target_exists in [false, true] {
        let (dir, one, _two, junction) = junction_skip_fixture();
        let target = dir.path().join("missing-target");
        if target_exists {
            std::fs::create_dir(&target).unwrap();
        }

        let output = iqleb()
            .args([
                "convert",
                "--json",
                "--to",
                "jsonl",
                "--skip-existing",
                "-o",
            ])
            .arg(&junction)
            .arg(&one)
            .output()
            .expect("run iqleb");

        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
        assert_eq!(value["skipped"], 1, "{target_exists}");
        assert_eq!(value["failed"], 0, "{target_exists}");
        assert_eq!(target.exists(), target_exists);
        assert!(std::fs::symlink_metadata(&junction).is_ok());
        assert_eq!(
            std::fs::read(&one).unwrap(),
            b"n
111
"
        );
        assert!(no_staging_file_remains(dir.path()));
    }
}

#[cfg(windows)]
#[test]
fn windows_skip_existing_batch_skips_a_dangling_junction_and_converts_the_rest() {
    let (dir, one, two, junction) = junction_skip_fixture();

    let output = iqleb()
        .args(["convert", "--json", "--to", "jsonl", "--skip-existing"])
        .args(["--jobs", "1"])
        .arg(&one)
        .arg(&two)
        .output()
        .expect("run iqleb");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
    assert_eq!(value["converted"], 1);
    assert_eq!(value["skipped"], 1);
    assert_eq!(value["failed"], 0);
    assert!(!dir.path().join("missing-target").exists());
    assert!(std::fs::symlink_metadata(&junction).is_ok());
    assert!(std::fs::read_to_string(dir.path().join("other.jsonl"))
        .unwrap()
        .contains("222"));
    assert!(no_staging_file_remains(dir.path()));
}
