use crate::common::{convert_in as convert, stderr_of, write_file};
use std::path::Path;
use std::process::Output;

const LOSSY: &str = "id\n0.1234567890123456789\n";
const CLEAN: &str = "id\n1\n";

fn assert_exit(output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{}", stderr_of(output));
}

fn read(dir: &Path, name: &str) -> Vec<u8> {
    std::fs::read(dir.join(name)).unwrap()
}

#[test]
fn every_failure_class_has_the_same_code_and_message_on_every_run() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", CLEAN);
    write_file(dir.path(), "blob", [0_u8, 1]);
    write_file(dir.path(), "blob.zzz", "x");
    write_file(dir.path(), "broken.parquet", "junk");
    for (args, code, wording) in [
        (&["missing.csv"][..], 1, "Could not read 'missing.csv'"),
        (&["nomatch*.csv"], 1, "No files match"),
        (&["blob"], 1, "unrecognized extension"),
        (&["blob.zzz"], 1, "unrecognized extension"),
        (&["data.csv", "--to", "png"], 1, "isn't supported"),
        (&["broken.parquet"], 1, "isn't valid"),
        (
            &["data.csv", "-o", "data.csv"],
            1,
            "doesn't match any output format",
        ),
        (&["data.csv", "--to", "nope"], 2, "invalid value 'nope'"),
        (&["data.csv", "--no-such-flag"], 2, "unexpected argument"),
        (
            &["data.csv", "-o", "a.parquet", "--output-dir", "out"],
            2,
            "cannot be used with",
        ),
        (
            &["data.csv", "--overwrite", "--skip-existing"],
            2,
            "cannot be used with",
        ),
    ] {
        let first = convert(dir.path(), args);
        let second = convert(dir.path(), args);
        assert_exit(&first, code);
        assert_exit(&second, code);
        assert!(first.stdout.is_empty(), "{args:?}");
        assert_eq!(stderr_of(&first), stderr_of(&second), "{args:?}");
        assert!(
            stderr_of(&first).contains(wording),
            "{args:?}: {}",
            stderr_of(&first)
        );
    }
    assert_eq!(read(dir.path(), "data.csv"), CLEAN.as_bytes());
    assert!(!dir.path().join("a.parquet").exists());
    assert!(!dir.path().join("out").exists());
}

#[test]
fn an_existing_output_is_kept_unless_overwrite_is_given() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", CLEAN);
    write_file(dir.path(), "data.jsonl", "old");

    assert_exit(
        &convert(
            dir.path(),
            &["data.csv", "--to", "jsonl", "--skip-existing"],
        ),
        0,
    );
    assert_eq!(read(dir.path(), "data.jsonl"), b"old");

    assert_exit(&convert(dir.path(), &["data.csv", "--to", "jsonl"]), 1);
    assert_eq!(read(dir.path(), "data.jsonl"), b"old");

    assert_exit(
        &convert(dir.path(), &["data.csv", "--to", "jsonl", "--overwrite"]),
        0,
    );
    assert_eq!(read(dir.path(), "data.jsonl"), b"{\"id\":1}\n");
}

#[test]
fn skip_existing_leaves_nothing_for_fail_on_loss_to_refuse() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ids.csv", LOSSY);
    write_file(dir.path(), "ids.xlsx", "old");
    let output = convert(
        dir.path(),
        &[
            "ids.csv",
            "--to",
            "xlsx",
            "--skip-existing",
            "--fail-on-loss",
        ],
    );
    assert_exit(&output, 0);
    assert_eq!(read(dir.path(), "ids.xlsx"), b"old");
}

#[test]
fn overwrite_does_not_let_a_refused_conversion_replace_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ids.csv", LOSSY);
    write_file(dir.path(), "ids.xlsx", "old");
    let output = convert(
        dir.path(),
        &["ids.csv", "--to", "xlsx", "--overwrite", "--fail-on-loss"],
    );
    assert_exit(&output, 3);
    assert_eq!(read(dir.path(), "ids.xlsx"), b"old");
}

#[test]
fn a_lossless_conversion_with_fail_on_loss_exits_zero() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", CLEAN);
    for to in ["xlsx", "jsonl", "parquet"] {
        let output = convert(dir.path(), &["data.csv", "--to", to, "--fail-on-loss"]);
        assert_exit(&output, 0);
    }
}
