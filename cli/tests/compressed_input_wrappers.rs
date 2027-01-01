use crate::common::{convert_in, iqleb, listing, run_on, run_on_two, stderr_of, write_file};
use iqleb_core::{DECOMPRESSED_INPUT_EXTENSIONS, INPUT_EXTENSIONS};

const CSV: &str = "id,name\n1,Amina\n2,Omar\n";

fn refusal(message: &str) -> bool {
    message.contains("has a compression suffix")
        && message.contains("Extract the file first, then convert what's inside.")
}

#[test]
fn converting_a_wrapped_parquet_is_refused_without_touching_the_destination() {
    let dir = tempfile::tempdir().expect("tempdir");
    let wrapped = write_file(dir.path(), "source.parquet.gz", CSV);
    let destination = write_file(dir.path(), "output.csv", "SENTINEL\n");

    let output = run_on_two(&["convert", "--to", "csv", "-o"], &destination, &wrapped);

    assert!(!output.status.success());
    let message = stderr_of(&output);
    assert!(refusal(&message), "{message}");
    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        "SENTINEL\n",
        "the seeded destination must survive the refusal"
    );
    assert_eq!(listing(dir.path()), ["output.csv", "source.parquet.gz"]);
}

#[test]
fn inspecting_a_wrapped_parquet_is_refused_with_the_same_message() {
    let dir = tempfile::tempdir().expect("tempdir");
    let wrapped = write_file(dir.path(), "source.parquet.zst", CSV);

    for args in [vec!["inspect"], vec!["inspect", "--json"]] {
        let output = run_on(&args, &wrapped);
        assert!(!output.status.success(), "{args:?}");
        assert!(refusal(&stderr_of(&output)), "{args:?}");
    }
}

#[test]
fn no_default_destination_is_planned_for_a_refused_wrapper() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "source.xlsx.gz", CSV);

    let output = run_on(
        &["convert", "--to", "csv"],
        dir.path().join("source.xlsx.gz"),
    );

    assert!(!output.status.success());
    assert!(refusal(&stderr_of(&output)));
    assert_eq!(listing(dir.path()), ["source.xlsx.gz"]);
}

#[test]
fn a_refused_wrapper_in_a_batch_leaves_its_siblings_converting() {
    let dir = tempfile::tempdir().expect("tempdir");
    let wrapped = write_file(dir.path(), "source.avro.bz2", CSV);
    let plain = write_file(dir.path(), "sibling.csv", CSV);
    let output_dir = dir.path().join("out");

    let output = iqleb()
        .args(["convert", "--to", "jsonl", "--output-dir"])
        .arg(&output_dir)
        .arg(&wrapped)
        .arg(&plain)
        .output()
        .expect("run iqleb batch convert");

    assert!(!output.status.success());
    let message = stderr_of(&output);
    assert!(refusal(&message), "{message}");
    assert_eq!(listing(&output_dir), ["sibling.jsonl"], "{message}");
}

#[test]
fn every_registered_extension_either_decompresses_or_is_refused_under_a_wrapper() {
    let dir = tempfile::tempdir().expect("tempdir");
    for ext in INPUT_EXTENSIONS {
        let wrapped = write_file(dir.path(), &format!("probe.{ext}.gz"), CSV);
        let output = run_on(&["inspect"], &wrapped);
        let message = stderr_of(&output);
        if *ext == "tar" {
            assert!(!refusal(&message), ".tar.gz is a TAR.GZ archive: {message}");
        } else if DECOMPRESSED_INPUT_EXTENSIONS.contains(ext) {
            assert!(!refusal(&message), ".{ext} must stay admitted: {message}");
        } else {
            assert!(refusal(&message), ".{ext} must be refused: {message}");
        }
    }
}

#[test]
fn a_refused_wrapper_carries_its_error_kind_and_path_in_json() {
    for (inputs, flags) in [
        (&["source.parquet.gz"][..], &["--to", "csv"][..]),
        (&["source.avro.bz2", "sibling.csv"], &["--to", "jsonl"]),
        (&["book.xlsx.gz"], &["--sheet", "all", "--to", "csv"]),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        for name in inputs {
            write_file(dir.path(), name, CSV);
        }
        let output = convert_in(dir.path(), &[&["--json"], flags, inputs].concat());
        assert!(!output.status.success(), "{inputs:?}");
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let result = &value["results"][0];
        assert_eq!(result["status"], "failed", "{value}");
        assert_eq!(
            result["errorKind"], "unsupported-compressed-input",
            "{value}"
        );
        assert_eq!(result["errorFields"]["path"], inputs[0], "{value}");
    }
}
