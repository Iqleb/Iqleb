use crate::common;

use crate::batch_support::CSV;
use common::{iqleb, outputs_named, stderr_of, stdout_of, write_file};
use std::path::PathBuf;

#[test]
fn verify_refuses_a_batch_holding_a_document_before_converting_anything() {
    let dir = tempfile::tempdir().expect("tempdir");
    let csv = write_file(dir.path(), "data.csv", CSV);
    let note = write_file(dir.path(), "note.html", "<p>Note</p>");

    for json in [false, true] {
        let mut command = iqleb();
        command.args(["convert", "--verify"]).args([&csv, &note]);
        if json {
            command.arg("--json");
        }
        let output = command.output().expect("run iqleb");

        assert!(!output.status.success());
        assert!(!dir.path().join("data.parquet").exists());
        assert!(!dir.path().join("note.docx").exists());
        assert!(output.stdout.is_empty(), "{}", stdout_of(&output));
        assert!(
            stderr_of(&output).contains("holds document content"),
            "{}",
            stderr_of(&output)
        );
    }
}

#[test]
fn verify_confirms_every_output_of_a_tabular_batch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let b = write_file(dir.path(), "b.csv", CSV);

    let output = iqleb()
        .args(["convert", "--verify", "--to", "tsv"])
        .args([&a, &b])
        .output()
        .expect("run iqleb");

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        stdout_of(&output).matches("(2 rows) ✓ verified").count(),
        2,
        "{}",
        stdout_of(&output)
    );
}

#[test]
fn a_crafted_arrow_file_fails_alone_and_the_rest_of_the_batch_converts() {
    let seeds =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/fuzz/corpus/arrow_ipc_read");
    let dir = tempfile::tempdir().unwrap();
    let inputs: Vec<PathBuf> = ["valid", "bad_enum", "huge_body", "null_rows"]
        .iter()
        .map(|name| {
            let bytes = std::fs::read(seeds.join(format!("{name}.arrow"))).unwrap();
            write_file(dir.path(), &format!("{name}.arrow"), bytes)
        })
        .collect();
    let result = iqleb()
        .args(["convert", "--to", "csv", "--json", "--jobs", "1"])
        .args(&inputs)
        .output()
        .unwrap();
    assert!(!result.status.success());
    let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(summary["converted"], 1, "{summary}");
    assert_eq!(summary["failed"], 3, "{summary}");
    assert!(dir.path().join("valid.csv").exists());
    assert!(outputs_named(dir.path(), "iqleb-tmp").is_empty());
    let text = String::from_utf8_lossy(&result.stdout);
    assert!(text.contains("bad_enum.arrow"), "{text}");
    assert!(text.contains("invalid-data"), "{text}");
}
