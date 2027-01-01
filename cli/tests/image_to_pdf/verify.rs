use super::{convert, picture};
use crate::common::{run_with_stdin, stderr_of, stdout_of};
use std::process::Output;

const REFUSAL: &str = "--verify can't check PDF output";

#[test]
fn verify_is_refused_before_a_single_image_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "photo.png", 40, 20);
    let target = dir.path().join("v.pdf");
    let output = convert(
        &["--to", "pdf", "--verify", "-o", target.to_str().unwrap()],
        &[&input],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).starts_with(REFUSAL),
        "{}",
        stderr_of(&output)
    );
    assert!(!target.exists());
}

#[test]
fn verify_refusal_under_json_is_not_a_write_failure() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "photo.png", 40, 20);
    let output = convert(&["--to", "pdf", "--verify", "--json"], &[&input]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    let summary: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    let row = &summary["results"][0];
    assert!(row["error"].as_str().unwrap().starts_with(REFUSAL), "{row}");
    assert!(row.get("errorKind").is_none(), "{row}");
    assert!(!dir.path().join("photo.pdf").exists());
}

#[test]
fn verify_refuses_a_whole_batch_without_writing_any_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let first = picture(dir.path(), "a.png", 40, 20);
    let second = picture(dir.path(), "b.jpg", 40, 20);
    let out_dir = dir.path().join("vd");
    let output = convert(
        &[
            "--to",
            "pdf",
            "--verify",
            "--output-dir",
            out_dir.to_str().unwrap(),
        ],
        &[&first, &second],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains(REFUSAL),
        "{}",
        stderr_of(&output)
    );
    assert!(!stderr_of(&output).contains("Failed while writing"));
    assert!(!out_dir.exists());
}

fn verified_from_stdin(to: &str, extra: &[&str]) -> (Output, bool) {
    let dir = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(picture(dir.path(), "in.png", 40, 20)).unwrap();
    let target = dir.path().join(format!("x.{to}"));
    let args = [
        "convert", "-", "--from", "png", "--to", to, "--verify", "-o",
    ];
    let output = run_with_stdin(
        &[&args[..], &[target.to_str().unwrap()], extra].concat(),
        &bytes,
    );
    (output, target.exists())
}

#[test]
fn piped_input_refuses_verify_with_pdf_output() {
    let (output, written) = verified_from_stdin("pdf", &[]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert_eq!(
        stderr_of(&output).trim_end(),
        "--verify can't check PDF output, so nothing was converted. Convert without --verify."
    );
    assert!(!written);
}

#[test]
fn piped_input_refuses_verify_with_pdf_output_under_json() {
    let (output, written) = verified_from_stdin("pdf", &["--json"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(!stderr_of(&output).contains("Failed while writing"));
    assert!(!written);
}

#[test]
fn piped_input_still_verifies_png_output() {
    let (output, written) = verified_from_stdin("bmp", &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(written);
}
