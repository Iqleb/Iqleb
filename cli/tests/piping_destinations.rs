#[cfg(windows)]
use crate::common::make_junction;
use crate::common::{
    big_csv, iqleb, no_staging_file_remains, run_publishing_when_staged, run_with_stdin, stderr_of,
    stdout_of, until_published_first, write_file, LATE_WRITER,
};
use crate::piping_support::CSV;

#[test]
fn stdin_to_file_writes_the_output() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.jsonl");

    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "-o",
            output.to_str().unwrap(),
        ],
        CSV,
    );
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );
}

#[test]
fn trailing_separator_stdin_output_is_rejected_before_staging_input() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out/");
    let output_arg = output.to_str().unwrap();

    let result = run_with_stdin(
        &[
            "convert", "-", "--from", "csv", "--to", "jsonl", "-o", output_arg,
        ],
        CSV,
    );

    assert!(!result.status.success());
    assert!(
        stderr_of(&result).contains("--output-dir"),
        "{}",
        stderr_of(&result)
    );
    assert!(!dir.path().join("out").exists());
}

#[test]
fn stdin_to_file_infers_the_target_from_the_output_extension() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.json");

    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "-o",
            output.to_str().unwrap(),
        ],
        CSV,
    );
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&output).unwrap())
            .expect("output is real JSON, not the CSV family default (Parquet)");
    assert_eq!(written[0]["name"], "Amina");
}

#[test]
fn stdin_to_file_infers_the_target_inside_a_compression_suffix() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.json.gz");

    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "-o",
            output.to_str().unwrap(),
        ],
        CSV,
    );
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    let restored = iqleb()
        .args(["convert", "--to", "jsonl", "-o", "-"])
        .arg(&output)
        .output()
        .expect("read the destination back");
    assert!(
        restored.status.success(),
        "stderr: {}",
        stderr_of(&restored)
    );
    assert_eq!(
        stdout_of(&restored),
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );
}

#[test]
fn stdin_to_file_rejects_a_destination_extension_iqleb_cannot_produce() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.csv");

    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "-o",
            output.to_str().unwrap(),
        ],
        CSV,
    );
    assert!(!out.status.success());
    assert!(
        stderr_of(&out).contains("--to"),
        "message: {}",
        stderr_of(&out)
    );
    assert!(
        !output.exists(),
        "a rejected inference must leave no destination behind"
    );
}

#[test]
fn stdin_to_file_honors_skip_existing() {
    let dir = tempfile::tempdir().unwrap();
    let output = write_file(dir.path(), "out.json", "OLD COMPLETE OUTPUT");

    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "json",
            "-o",
            output.to_str().unwrap(),
            "--skip-existing",
        ],
        CSV,
    );

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(
        std::fs::read(&output).unwrap(),
        b"OLD COMPLETE OUTPUT",
        "the existing output must not be touched"
    );
    assert!(
        stdout_of(&out).contains("skipped: already exists"),
        "stdout: {}",
        stdout_of(&out)
    );
}

#[test]
fn stdin_to_file_preserves_an_output_published_after_its_precheck() {
    let data = big_csv();
    let (dir, output) = until_published_first(|| {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("out.json");
        let mut command = iqleb();
        command
            .args(["convert", "-", "--from", "csv", "--to", "json", "-o"])
            .arg(&destination)
            .arg("--skip-existing");
        run_publishing_when_staged(command, data.as_bytes(), dir.path(), &destination)
            .map(|output| (dir, output))
    });

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(
        stdout_of(&output).contains("skipped: already exists"),
        "stdout: {}",
        stdout_of(&output)
    );
    assert_eq!(
        std::fs::read(dir.path().join("out.json")).unwrap(),
        LATE_WRITER
    );
    assert!(no_staging_file_remains(dir.path()));
}

#[cfg(windows)]
#[test]
fn windows_stdin_skip_existing_nul_reports_a_skipped_output() {
    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "-o",
            "NUL",
            "--skip-existing",
        ],
        CSV,
    );

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert!(
        stdout_of(&out).contains("skipped: already exists"),
        "stdout: {}",
        stdout_of(&out)
    );
}

#[test]
fn stdin_to_file_skip_existing_converts_a_missing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.jsonl");

    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "-o",
            output.to_str().unwrap(),
            "--skip-existing",
        ],
        CSV,
    );

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );
}

#[test]
fn stdin_to_file_replaces_an_existing_destination_with_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let output = write_file(dir.path(), "out.jsonl", "stale");

    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "-o",
            output.to_str().unwrap(),
            "--overwrite",
        ],
        CSV,
    );

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );
}

#[cfg(unix)]
#[test]
fn a_fifo_output_is_refused_with_a_pointer_to_standard_output() {
    use std::os::unix::fs::FileTypeExt;

    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", CSV);
    let fifo = dir.path().join("out.jsonl");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo {}", fifo.display());
    let fifo_arg = fifo.to_str().unwrap();

    for out in [
        iqleb()
            .arg("convert")
            .arg(&csv)
            .args(["--to", "jsonl", "-o", fifo_arg])
            .output()
            .expect("run iqleb"),
        run_with_stdin(
            &[
                "convert", "-", "--from", "csv", "--to", "jsonl", "-o", fifo_arg,
            ],
            CSV,
        ),
    ] {
        let stderr = stderr_of(&out);
        assert!(!out.status.success(), "stderr: {stderr}");
        assert!(
            stderr.contains(&format!("Failed while writing '{fifo_arg}'")),
            "{stderr}"
        );
        assert!(stderr.contains("use -o - "), "{stderr}");
    }
    assert!(std::fs::symlink_metadata(&fifo)
        .unwrap()
        .file_type()
        .is_fifo());
}

#[test]
fn an_impossible_sampled_date_converts_to_a_file_without_a_late_value_note() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(
        dir.path(),
        "orders.csv",
        "id,shipped\n1,0000-00-00\n2,2024-01-02\n",
    );
    let output = dir.path().join("orders.tsv");

    let out = iqleb()
        .args(["convert"])
        .arg(&csv)
        .args(["--to", "tsv", "-o"])
        .arg(&output)
        .output()
        .expect("run iqleb");

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert!(!stderr_of(&out).contains("inference sample"));
}

#[cfg(windows)]
#[test]
fn windows_stdin_to_file_skips_a_dangling_junction_without_a_payload() {
    for target_exists in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let junction = dir.path().join("out.jsonl");
        let target = dir.path().join("missing-target");
        make_junction(&junction, &target);
        if target_exists {
            std::fs::create_dir(&target).unwrap();
        }

        let out = run_with_stdin(
            &[
                "convert",
                "-",
                "--from",
                "csv",
                "--to",
                "jsonl",
                "-o",
                junction.to_str().unwrap(),
                "--skip-existing",
            ],
            "",
        );

        assert!(out.status.success(), "stderr: {}", stderr_of(&out));
        assert!(
            stdout_of(&out).contains("skipped: already exists"),
            "stdout: {}",
            stdout_of(&out)
        );
        assert_eq!(target.exists(), target_exists);
        assert!(std::fs::symlink_metadata(&junction).is_ok());
        assert!(no_staging_file_remains(dir.path()));
    }
}
