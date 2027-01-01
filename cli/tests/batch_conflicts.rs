use crate::common::{convert_in as convert, listing, stderr_of, write_file};
use serde_json::Value;
use std::path::Path;
use std::process::Output;

const CSV: &str = "a\n1\n";
const PPM: &[u8] = b"P6\n1 1\n255\nabc";

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stderr_of(output)))
}

fn column<'a>(document: &'a Value, key: &str) -> Vec<&'a str> {
    document["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|result| result[key].as_str().expect("text"))
        .collect()
}

fn two_folders_with_one_stem(dir: &Path) {
    for folder in ["a", "b"] {
        std::fs::create_dir(dir.join(folder)).unwrap();
        write_file(&dir.join(folder), "t.csv", CSV);
    }
}

#[test]
fn a_mixed_batch_converts_the_valid_files_and_reports_the_rest_in_input_order() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "table.csv", CSV);
    write_file(dir.path(), "bad.parquet", "junk");
    write_file(dir.path(), "picture.ppm", PPM);
    let output = convert(
        dir.path(),
        &[
            "table.csv",
            "missing.csv",
            "bad.parquet",
            "picture.ppm",
            "--output-dir",
            "out",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    let summary = json(&output);
    assert_eq!(summary["total"], 4);
    assert_eq!(summary["converted"], 2);
    assert_eq!(summary["failed"], 2);
    assert_eq!(
        column(&summary, "input"),
        ["table.csv", "missing.csv", "bad.parquet", "picture.ppm"]
    );
    assert_eq!(
        column(&summary, "status"),
        ["converted", "failed", "failed", "converted"]
    );
    assert_eq!(
        listing(&dir.path().join("out")),
        ["picture.png", "table.parquet"]
    );
}

#[test]
fn one_stem_from_two_folders_is_refused_before_anything_is_created() {
    let dir = tempfile::tempdir().unwrap();
    two_folders_with_one_stem(dir.path());
    let args = [
        "a/t.csv",
        "b/t.csv",
        "--output-dir",
        "out",
        "--to",
        "jsonl",
        "--json",
    ];
    for policy in [&[][..], &["--overwrite"], &["--skip-existing"]] {
        let output = convert(dir.path(), &[&args[..], policy].concat());
        assert_eq!(output.status.code(), Some(1), "{policy:?}");
        assert!(output.stdout.is_empty(), "{policy:?}");
        assert!(
            stderr_of(&output).contains("would both write"),
            "{policy:?}"
        );
        assert!(!dir.path().join("out").exists(), "{policy:?}");
    }

    let planned = convert(dir.path(), &[&args[..], &["--dry-run"]].concat());
    assert_eq!(planned.status.code(), Some(1));
    let plan = json(&planned);
    assert_eq!(plan["refused"], 2);
    assert_eq!(plan["would_convert"], 0);
    assert_eq!(column(&plan, "status"), ["refused", "refused"]);
    for error in column(&plan, "error") {
        assert!(error.contains("would both write"), "{error}");
    }
    assert!(!dir.path().join("out").exists());
}

#[test]
fn two_formats_sharing_a_stem_collide_and_keep_the_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "t.csv", CSV);
    write_file(dir.path(), "t.json", "[{\"a\":1}]");
    write_file(dir.path(), "t.parquet", "kept");
    let output = convert(
        dir.path(),
        &["t.csv", "t.json", "--to", "parquet", "--overwrite"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("would both write"));
    assert_eq!(
        std::fs::read(dir.path().join("t.parquet")).unwrap(),
        b"kept"
    );
}

#[test]
fn skip_existing_fills_only_the_gaps_of_an_output_dir_and_a_rerun_skips_all() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "one.csv", CSV);
    write_file(dir.path(), "two.csv", CSV);
    std::fs::create_dir(dir.path().join("out")).unwrap();
    write_file(&dir.path().join("out"), "one.jsonl", "kept");
    let args = [
        "one.csv",
        "two.csv",
        "--to",
        "jsonl",
        "--output-dir",
        "out",
        "--json",
    ];
    let read = |name: &str| std::fs::read(dir.path().join("out").join(name)).unwrap();

    let first = convert(dir.path(), &[&args[..], &["--skip-existing"]].concat());
    assert_eq!(first.status.code(), Some(0), "{}", stderr_of(&first));
    assert_eq!(column(&json(&first), "status"), ["skipped", "converted"]);
    assert_eq!(read("one.jsonl"), b"kept");
    assert_eq!(read("two.jsonl"), b"{\"a\":1}\n");

    let again = convert(dir.path(), &[&args[..], &["--skip-existing"]].concat());
    assert_eq!(again.status.code(), Some(0), "{}", stderr_of(&again));
    assert_eq!(column(&json(&again), "status"), ["skipped", "skipped"]);

    let overwrite = convert(dir.path(), &[&args[..], &["--overwrite"]].concat());
    assert_eq!(
        overwrite.status.code(),
        Some(0),
        "{}",
        stderr_of(&overwrite)
    );
    assert_eq!(
        column(&json(&overwrite), "status"),
        ["converted", "converted"]
    );
    assert_eq!(read("one.jsonl"), b"{\"a\":1}\n");
}

#[test]
fn a_dry_run_predicts_the_outputs_and_counts_of_the_real_run() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "kept.csv", CSV);
    write_file(dir.path(), "kept.jsonl", "old");
    write_file(dir.path(), "new.csv", CSV);
    let args = [
        "kept.csv",
        "new.csv",
        "missing.csv",
        "--to",
        "jsonl",
        "--skip-existing",
        "--json",
    ];

    let planned = convert(dir.path(), &[&args[..], &["--dry-run"]].concat());
    assert_eq!(planned.status.code(), Some(1));
    assert!(!dir.path().join("new.jsonl").exists());
    let plan = json(&planned);

    let ran = convert(dir.path(), &args);
    assert_eq!(ran.status.code(), Some(1));
    let summary = json(&ran);

    assert_eq!(plan["total"], summary["total"]);
    assert_eq!(plan["would_convert"], summary["converted"]);
    assert_eq!(plan["would_skip"], summary["skipped"]);
    assert_eq!(plan["refused"], summary["failed"]);
    assert_eq!(column(&plan, "input"), column(&summary, "input"));
    assert_eq!(column(&plan, "output"), column(&summary, "output"));
}
