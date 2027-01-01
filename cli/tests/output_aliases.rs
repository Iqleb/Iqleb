use crate::common::{inspect_json, run_on, run_on_two, stderr_of, write_file};
use std::path::Path;

fn convert_as(to: &str, output: &Path, input: &Path) {
    let run = run_on_two(&["convert", "--to", to, "-o"], output, input);
    assert!(run.status.success(), "stderr: {}", stderr_of(&run));
    assert!(output.exists());
}

fn refusal(to: &str, output: &Path, input: &Path) -> String {
    let run = run_on_two(&["convert", "--to", to, "-o"], output, input);
    assert!(!run.status.success());
    stderr_of(&run)
}

fn assert_reopens(path: &Path, format: &str, rows: u64) {
    let parsed = inspect_json(path);
    assert_eq!(parsed["format"], format);
    assert_eq!(parsed["rowCount"], rows);
}

#[test]
fn tabular_aliases_write_the_default_and_the_explicit_extension() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "records.csv", "id,name\n1,Amina\n2,Omar\n");

    for (alias, format) in [("ndjson", "jsonl"), ("feather", "arrow")] {
        let output = run_on(&["convert", "--to", alias], &csv);
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        let canonical = std::fs::read(dir.path().join(format!("records.{format}"))).unwrap();

        let explicit = dir.path().join(format!("out.{alias}"));
        convert_as(alias, &explicit, &csv);
        assert_eq!(canonical, std::fs::read(&explicit).unwrap());
        assert_reopens(&explicit, format, 2);
    }
}

#[test]
fn alias_case_insensitivity_and_validation() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let csv = write_file(dir.path(), "case.csv", "k,v\n1,one\n");

    convert_as("NDJSON", &path("upper.ndjson"), &csv);
    convert_as("Feather", &path("upper.feather"), &csv);

    let jsonl = write_file(dir.path(), "test.jsonl", "{\"k\":1}\n");
    let message = refusal("ndjson", &path("out.jsonl"), &jsonl);
    assert!(
        message.contains("is already JSONL") || message.contains("already in that format"),
        "expected self-conversion error, got: {message}"
    );

    let message = refusal("feather", &path("out.arrow"), &path("upper.feather"));
    assert!(
        message.contains("already in that format") || message.contains("already Arrow"),
        "expected self-conversion error, got: {message}"
    );

    let message = refusal("feather", &path("bad.feather.gz"), &csv);
    assert!(
        message.contains("Arrow IPC does not support compression extensions")
            || message.contains("compression"),
        "expected compression rejection, got: {message}"
    );

    let compressed = path("stream.ndjson.gz");
    convert_as("ndjson", &compressed, &csv);
    assert_reopens(&compressed, "jsonl", 1);
}

#[test]
fn jfif_alias_writes_jpeg_default_and_explicit_extension() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sample.png");
    image::RgbImage::from_pixel(8, 6, image::Rgb([30, 80, 120]))
        .save(&source)
        .unwrap();
    for (flag, name) in [("jfif", "lower.jfif"), ("JFIF", "upper.jfif")] {
        let explicit = dir.path().join(name);
        convert_as(flag, &explicit, &source);
        let bytes = std::fs::read(&explicit).unwrap();
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::ImageFormat::Jpeg
        );
    }
    let output = run_on(&["convert", "--to", "jfif"], &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(dir.path().join("sample.jpg").exists());
}
