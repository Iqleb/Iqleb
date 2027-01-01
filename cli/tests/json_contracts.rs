use crate::archive_routes::tar_with;
use crate::common::{core_fixture, run_in as run, stderr_of, write_file};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Output;

const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\nhi\n";

fn keys(value: &Value) -> BTreeSet<&str> {
    value
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect()
}

fn summary(output: &Output, converted: u64, skipped: u64, failed: u64) -> Value {
    let summary: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stderr_of(output)));
    assert_eq!(
        keys(&summary),
        BTreeSet::from([
            "schemaVersion",
            "total",
            "converted",
            "skipped",
            "failed",
            "results"
        ])
    );
    assert_eq!(summary["total"], converted + skipped + failed);
    assert_eq!(summary["converted"], converted);
    assert_eq!(summary["skipped"], skipped);
    assert_eq!(summary["failed"], failed);
    assert_eq!(
        summary["results"].as_array().unwrap().len() as u64,
        converted + skipped + failed
    );
    summary
}

pub(crate) fn wav() -> Vec<u8> {
    let mut file = b"RIFF".to_vec();
    file.extend(40_u32.to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend([1, 0, 1, 0]);
    file.extend(8_000_u32.to_le_bytes());
    file.extend(16_000_u32.to_le_bytes());
    file.extend([2, 0, 16, 0]);
    file.extend(b"data");
    file.extend(4_u32.to_le_bytes());
    file.extend([0, 0, 1, 0]);
    file
}

fn populate(dir: &Path) {
    write_file(dir, "table.csv", "id,name\n1,Amina\n2,Omar\n");
    write_file(dir, "image.ppm", b"P6\n2 2\n255\nabcdefghijkl");
    write_file(dir, "sound.wav", wav());
    write_file(dir, "words.srt", SRT);
    tar_with(dir, "pack.tar", &[("a.txt", b"hi")]);
    write_file(dir, "shape.obj", "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    write_file(dir, "page.md", "# T\n\nbody\n");
    let fixtures = core_fixture("");
    for (from, to) in [
        ("video/mov-hevc-aac-rotated.mov", "clip.mov"),
        ("fonts/metadata.woff", "face.woff"),
    ] {
        std::fs::copy(fixtures.join(from), dir.join(to)).expect("copy fixture");
    }
}

#[test]
fn a_converted_result_has_the_same_core_keys_in_every_family() {
    let dir = tempfile::tempdir().unwrap();
    populate(dir.path());
    for (input, to, output_name) in [
        ("table.csv", "jsonl", "table.jsonl"),
        ("image.ppm", "png", "image.png"),
        ("sound.wav", "flac", "sound.flac"),
        ("words.srt", "vtt", "words.vtt"),
        ("pack.tar", "zip", "pack.zip"),
        ("shape.obj", "stl", "shape.stl"),
        ("page.md", "docx", "page.docx"),
        ("clip.mov", "mp4", "clip.mp4"),
        ("face.woff", "ttf", "face.ttf"),
    ] {
        let output = run(dir.path(), &["convert", input, "--to", to, "--json"]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{input}: {}",
            stderr_of(&output)
        );
        let summary = summary(&output, 1, 0, 0);
        let entry = &summary["results"][0];
        let present = keys(entry);
        let core = BTreeSet::from(["input", "output", "status", "maturity"]);
        assert!(core.is_subset(&present), "{input}: {present:?}");
        let allowed = BTreeSet::from([
            "input",
            "output",
            "status",
            "maturity",
            "rows",
            "document",
            "image",
            "notes",
            "noteDetails",
        ]);
        assert!(present.is_subset(&allowed), "{input}: {present:?}");
        assert_eq!(entry["status"], "converted", "{input}");
        assert_eq!(entry["input"], input);
        assert_eq!(entry["output"], output_name);
        assert!(entry["maturity"].is_string(), "{input}");
        assert_eq!(present.contains("rows"), input == "table.csv", "{input}");
        assert_eq!(present.contains("document"), input == "page.md", "{input}");
    }
}

#[test]
fn a_document_result_reports_fidelity_and_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    populate(dir.path());
    let output = run(
        dir.path(),
        &["convert", "page.md", "--to", "docx", "--json"],
    );
    let summary = summary(&output, 1, 0, 0);
    let document = &summary["results"][0]["document"];
    assert_eq!(
        keys(document),
        BTreeSet::from(["pages", "fallbackPages", "fidelity", "diagnostics"])
    );
    assert!(document["fidelity"].is_string());
    assert!(document["diagnostics"].is_array());
}

#[test]
fn a_verified_result_adds_only_the_verification_level() {
    let dir = tempfile::tempdir().unwrap();
    populate(dir.path());
    let output = run(
        dir.path(),
        &[
            "convert",
            "table.csv",
            "--to",
            "jsonl",
            "--verify",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    let summary = summary(&output, 1, 0, 0);
    let entry = &summary["results"][0];
    assert_eq!(
        keys(entry),
        BTreeSet::from([
            "input",
            "output",
            "status",
            "rows",
            "maturity",
            "verification"
        ])
    );
    assert_eq!(entry["verification"], "counts");
}

#[test]
fn a_skipped_result_names_only_the_input_output_and_status() {
    let dir = tempfile::tempdir().unwrap();
    populate(dir.path());
    write_file(dir.path(), "image.png", "kept");
    let output = run(
        dir.path(),
        &[
            "convert",
            "image.ppm",
            "--to",
            "png",
            "--skip-existing",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    let summary = summary(&output, 0, 1, 0);
    let entry = &summary["results"][0];
    assert_eq!(keys(entry), BTreeSet::from(["input", "output", "status"]));
    assert_eq!(entry["status"], "skipped");
}

#[test]
fn damaged_files_of_every_family_keep_the_failed_result_contract() {
    let dir = tempfile::tempdir().unwrap();
    for (name, to) in [
        ("bad.parquet", "csv"),
        ("bad.png", "bmp"),
        ("bad.wav", "flac"),
        ("bad.mp4", "mov"),
        ("bad.srt", "vtt"),
        ("bad.zip", "tar"),
        ("bad.ttf", "woff"),
        ("bad.stl", "obj"),
        ("bad.docx", "markdown"),
        ("bad.pdf", "markdown"),
    ] {
        write_file(dir.path(), name, "junkjunkjunk");
        let converted = run(dir.path(), &["convert", name, "--to", to, "--json"]);
        assert_eq!(converted.status.code(), Some(1), "{name}");
        let summary = summary(&converted, 0, 0, 1);
        let entry = &summary["results"][0];
        assert_eq!(
            keys(entry),
            BTreeSet::from([
                "input",
                "output",
                "status",
                "error",
                "errorKind",
                "errorFields"
            ]),
            "{name}: {entry}"
        );
        assert_eq!(entry["status"], "failed", "{name}");
        assert!(!entry["error"].as_str().unwrap().is_empty(), "{name}");
        assert!(!entry["errorKind"].as_str().unwrap().is_empty(), "{name}");
        assert!(entry["errorFields"].is_object(), "{name}");
        assert!(!converted.stderr.is_empty(), "{name}");

        let inspected = run(dir.path(), &["inspect", name, "--json"]);
        assert_eq!(inspected.status.code(), Some(1), "{name}");
        assert!(inspected.stdout.is_empty(), "{name}");
        assert!(stderr_of(&inspected).contains(name), "{name}");
    }
}

#[test]
fn inspect_json_prints_nothing_to_stdout_when_the_input_cannot_be_read() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.unknown", "x");
    for name in ["missing.csv", "data.unknown"] {
        let output = run(dir.path(), &["inspect", name, "--json"]);
        assert_eq!(output.status.code(), Some(1), "{name}");
        assert!(output.stdout.is_empty(), "{name}");
        assert!(stderr_of(&output).contains(name), "{name}");
    }
}

#[test]
fn json_usage_errors_exit_two_with_an_empty_stdout() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a\n1\n");
    for args in [
        &["formats", "--json", "--bogus"][..],
        &["formats", "--json", "data.csv"],
        &["inspect", "--json"],
        &["convert", "--json"],
        &["convert", "data.csv", "--json", "--to", "nope"],
        &[
            "convert",
            "data.csv",
            "--json",
            "--overwrite",
            "--skip-existing",
        ],
    ] {
        let output = run(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
}
