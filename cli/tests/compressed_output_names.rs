use crate::common::{
    inspect_json, outputs_named, run_on, run_on_two, stderr_of, stdout_of, write_file,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const CSV: &str = "id,name\n1,Amina\n2,Omar\n";
const JSON: &str = r#"[{"id":1,"name":"Amina"},{"id":2,"name":"Omar"}]"#;

fn compressed_fixture(dir: &Path, name: &str, to: &str) -> PathBuf {
    let source = match to {
        "json" => write_file(dir, "seed.csv", CSV),
        _ => write_file(dir, "seed.json", JSON),
    };
    let wrapped = dir.join(name);
    let output = run_on_two(&["convert", "--to", to, "-o"], &wrapped, &source);
    assert!(output.status.success(), "{name}: {}", stderr_of(&output));
    std::fs::remove_file(&source).expect("remove the seed input");
    wrapped
}

fn assert_values(path: &Path, expected: Value) {
    assert_eq!(inspect_json(path)["sample"], expected, "{}", path.display());
}

#[test]
fn every_wrapper_plans_a_destination_without_the_inner_extension() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, inner) in [
        ("report.csv.gz", "csv"),
        ("report.jsonl.zst", "jsonl"),
        ("report.json.zstd", "json"),
        ("report.tsv.bz2", "tsv"),
        ("report.csv.xz", "csv"),
        ("report.jsonl.lzma", "jsonl"),
    ] {
        let case = dir.path().join(name);
        std::fs::create_dir(&case).expect("case directory");
        let input = compressed_fixture(&case, name, inner);

        let output = run_on(&["convert", "--to", "parquet"], &input);
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        assert_eq!(
            outputs_named(&case, "parquet"),
            vec!["report.parquet".to_string()],
            "{name}"
        );
        assert_values(
            &case.join("report.parquet"),
            json!([["1", "Amina"], ["2", "Omar"]]),
        );
    }
}

#[test]
fn explicit_output_compression_adds_one_suffix_after_the_corrected_stem() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = compressed_fixture(dir.path(), "report.csv.gz", "csv");

    let output = run_on(
        &["convert", "--to", "jsonl", "--output-compression", "gzip"],
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        outputs_named(dir.path(), "gz"),
        vec!["report.csv.gz".to_string(), "report.jsonl.gz".to_string()]
    );
    assert_values(
        &dir.path().join("report.jsonl.gz"),
        json!([["1", "Amina"], ["2", "Omar"]]),
    );
}

#[test]
fn re_encoding_a_compressed_input_into_its_own_format_is_refused_by_the_format_matrix() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = compressed_fixture(dir.path(), "report.csv.gz", "csv");
    let before = std::fs::read(&input).expect("read the fixture");

    let output = run_on(
        &["convert", "--to", "csv", "--output-compression", "gzip"],
        &input,
    );
    assert!(!output.status.success());
    let message = stderr_of(&output);
    assert!(message.contains("isn't supported"), "{message}");
    assert!(!message.contains("-o "), "{message}");
    assert_eq!(std::fs::read(&input).expect("read the fixture"), before);
}

#[test]
fn a_wrapped_and_plain_pair_collide_on_the_shared_stem() {
    let dir = tempfile::tempdir().expect("tempdir");
    let wrapped = compressed_fixture(dir.path(), "report.csv.gz", "csv");
    let plain = write_file(dir.path(), "report.csv", CSV);

    let output = run_on_two(&["convert", "--to", "parquet"], &wrapped, &plain);
    assert!(!output.status.success());
    let message = stderr_of(&output);
    assert!(message.contains("would both write"), "{message}");
    assert!(outputs_named(dir.path(), "parquet").is_empty(), "{message}");
}

#[test]
fn skip_existing_sees_the_corrected_destination() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = compressed_fixture(dir.path(), "report.csv.gz", "csv");
    let existing = dir.path().join("report.parquet");
    std::fs::write(&existing, b"keep this destination").expect("seed the destination");

    let output = run_on(&["convert", "--to", "parquet", "--skip-existing"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("skipped: already exists"));
    assert_eq!(
        std::fs::read(&existing).expect("read the destination"),
        b"keep this destination"
    );
    assert_eq!(
        outputs_named(dir.path(), "parquet"),
        vec!["report.parquet".to_string()]
    );
}
