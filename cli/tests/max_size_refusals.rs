use crate::common::{
    listing as directory_listing, run_on, run_on_last, run_on_two, run_with_stdin, stderr_of,
    stdout_of, write_file,
};
use std::process::Output;

const CSV: &str = "a,b\n1,x\n2,y\n";
const REFUSAL: &str = "--max-size only applies to JPEG output from an image, not ";

fn assert_refused(output: &Output, label: &str) {
    assert_eq!(output.status.code(), Some(1), "{label}");
    assert!(
        stderr_of(output).contains(REFUSAL),
        "{label}: {}",
        stderr_of(output)
    );
    assert!(
        !stderr_of(output).contains("Failed while writing"),
        "{label}: {}",
        stderr_of(output)
    );
    assert_eq!(stdout_of(output), "", "{label} wrote to stdout");
}

#[test]
fn file_target_refuses_max_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", CSV);
    let out = dir.path().join("m1.json");
    let output = run_on_last(
        &["convert", "--to", "json", "--max-size", "5KB"],
        &input,
        &["-o"],
        &out,
    );
    assert_refused(&output, "file");
    assert_eq!(
        stderr_of(&output).trim_end(),
        "--max-size only applies to JPEG output from an image, not from CSV input."
    );
    assert!(!out.exists());
}

#[test]
fn stdin_to_file_refuses_max_size() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("s1.json");
    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "json",
            "--max-size",
            "5KB",
            "-o",
            out.to_str().unwrap(),
        ],
        CSV,
    );
    assert_refused(&output, "stdin to file");
    assert!(!out.exists());
}

#[test]
fn stdin_to_stdout_refuses_max_size_with_or_without_an_output_flag() {
    let args = [
        "convert",
        "-",
        "--from",
        "csv",
        "--to",
        "json",
        "--max-size",
        "5KB",
    ];
    for output in [&["-o", "-"][..], &[]] {
        assert_refused(
            &run_with_stdin(&[&args[..], output].concat(), CSV),
            &format!("stdin with {output:?}"),
        );
    }
}

#[test]
fn file_to_stdout_refuses_max_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", CSV);
    let output = run_on(
        &["convert", "--to", "json", "-o", "-", "--max-size", "5KB"],
        &input,
    );
    assert_refused(&output, "file to stdout");
}

#[test]
fn image_to_stdout_keeps_the_pipe_refusal_not_the_size_one() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.png", "not a png");
    let output = run_on(
        &["convert", "--to", "jpeg", "-o", "-", "--max-size", "50KB"],
        &input,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        !stderr_of(&output).contains(REFUSAL),
        "{}",
        stderr_of(&output)
    );
    assert_eq!(stdout_of(&output), "");
}

fn fixture(dir: &std::path::Path, source: &str, name: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(source),
        &path,
    )
    .unwrap();
    path
}

#[test]
fn document_inputs_refuse_max_size_and_write_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let notes = write_file(dir.path(), "notes.md", "# T\n\nhello\n");
    let docx = fixture(
        dir.path(),
        "core/tests/fixtures/docx/lo-strong-emphasis.docx",
        "letter.docx",
    );
    let pdf = fixture(
        dir.path(),
        "core/tests/fixtures/pdf/contents-graphics-state-array.pdf",
        "scan.pdf",
    );
    let cases = [
        (&notes, "docx"),
        (&notes, "plain-text"),
        (&docx, "markdown"),
        (&docx, "plain-text"),
        (&pdf, "docx"),
    ];
    for (index, (input, to)) in cases.into_iter().enumerate() {
        let out = dir.path().join(format!("out{index}"));
        let output = run_on_last(
            &["convert", "--to", to, "--max-size", "1KB"],
            input,
            &["-o"],
            &out,
        );
        assert_refused(&output, &format!("{} to {to}", input.display()));
    }
    assert_eq!(
        directory_listing(dir.path()),
        ["letter.docx", "notes.md", "scan.pdf"]
    );
}

#[test]
fn document_to_stdout_refuses_max_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.md", "# T\n\nhello\n");
    let output = run_on(
        &[
            "convert",
            "--to",
            "plain-text",
            "-o",
            "-",
            "--max-size",
            "1KB",
        ],
        &input,
    );
    assert_refused(&output, "document to stdout");
}

#[test]
fn mixed_batch_judges_each_input_on_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let notes = write_file(dir.path(), "notes.md", "# T\n\nhello\n");
    let image = fixture(dir.path(), "src-tauri/icons/32x32.png", "img.png");
    let output = run_on_two(&["convert", "--max-size", "50KB"], &notes, &image);
    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains(REFUSAL) && stderr.contains("notes.md: --max-size"),
        "{stderr}"
    );
    assert!(stderr.contains("2 of 2 conversions failed"), "{stderr}");
    assert_eq!(directory_listing(dir.path()), ["img.png", "notes.md"]);
}

#[test]
fn image_to_a_non_jpeg_target_names_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let image = fixture(dir.path(), "src-tauri/icons/32x32.png", "img.png");
    for (target, label) in [
        ("webp", "WEBP"),
        ("tiff", "TIFF"),
        ("bmp", "BMP"),
        ("gif", "GIF"),
    ] {
        let out = dir.path().join(format!("out.{target}"));
        let output = run_on_last(
            &["convert", "--to", target, "--max-size", "50KB"],
            &image,
            &["-o"],
            &out,
        );
        assert_refused(&output, target);
        assert_eq!(
            stderr_of(&output).trim_end(),
            format!("--max-size only applies to JPEG output from an image, not {label}.")
        );
        assert!(!out.exists());
    }
    assert_eq!(directory_listing(dir.path()), ["img.png"]);
}

#[test]
fn page_all_to_a_non_jpeg_target_refuses_once_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let image = fixture(dir.path(), "src-tauri/icons/32x32.png", "img.png");
    let output = run_on(
        &[
            "convert",
            "--to",
            "webp",
            "--page",
            "all",
            "--max-size",
            "50KB",
        ],
        &image,
    );
    assert_refused(&output, "page all");
    assert_eq!(
        stderr_of(&output).trim_end(),
        format!(
            "{}: --max-size only applies to JPEG output from an image, not WEBP.\n1 of 1 conversions failed.",
            image.display()
        )
    );
    assert_eq!(directory_listing(dir.path()), ["img.png"]);
}

#[test]
fn json_refusal_is_not_a_write_failure() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", CSV);
    let output = run_on(
        &["convert", "--to", "json", "--max-size", "5KB", "--json"],
        &input,
    );
    assert_eq!(output.status.code(), Some(1));
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("--max-size only applies to JPEG output from an image"),
        "{stdout}"
    );
    for forbidden in ["write-failed", "foreign", "Failed while writing"] {
        assert!(!stdout.contains(forbidden), "{forbidden}: {stdout}");
    }
    assert_eq!(directory_listing(dir.path()), ["a.csv"]);
}

#[test]
fn a_valid_jpeg_image_still_converts_next_to_a_refused_input() {
    let dir = tempfile::tempdir().unwrap();
    let image = fixture(dir.path(), "src-tauri/icons/32x32.png", "img.png");
    let notes = write_file(dir.path(), "notes.md", "# T\n\nhello\n");
    let output = run_on_two(
        &["convert", "--to", "jpeg", "--max-size", "50KB"],
        &image,
        &notes,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("1 of 2 conversions failed"));
    assert_eq!(
        directory_listing(dir.path()),
        ["img.jpg", "img.png", "notes.md"]
    );
}

#[test]
fn an_unsupported_conversion_is_still_refused_as_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", CSV);
    let out = dir.path().join("s.png");
    let piped = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "png",
            "--max-size",
            "5KB",
            "-o",
            out.to_str().unwrap(),
        ],
        CSV,
    );
    assert!(
        stderr_of(&piped).contains("isn't supported"),
        "{}",
        stderr_of(&piped)
    );
    let batch = run_on_two(
        &["convert", "--to", "png", "--max-size", "5KB"],
        &input,
        &input,
    );
    assert!(
        stderr_of(&batch).contains("isn't supported"),
        "{}",
        stderr_of(&batch)
    );
}
