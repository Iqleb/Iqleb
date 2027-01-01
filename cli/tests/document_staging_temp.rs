use crate::common;
use crate::pdf_to_docx::text_pdf;
use crate::temp_folder_text;

use common::{iqleb, write_file};
use std::path::Path;

const MARKDOWN: &[u8] = b"# Hi\n\ntext\n";

fn convert_with_temp(input: &Path, temp: &Path, json: bool) -> std::process::Output {
    let mut command = iqleb();
    command.args(["convert", "--overwrite"]);
    if json {
        command.arg("--json");
    }
    command
        .arg(input)
        .env("TMPDIR", temp)
        .env("TMP", temp)
        .env("TEMP", temp)
        .output()
        .expect("run iqleb")
}

fn unusable_folders(dir: &Path) -> [std::path::PathBuf; 2] {
    [
        dir.join("no-such-temp-folder"),
        write_file(dir, "temp-is-a-file", b"x"),
    ]
}

fn inputs(dir: &Path) -> [std::path::PathBuf; 2] {
    [
        write_file(dir, "a.md", MARKDOWN),
        write_file(dir, "a.pdf", text_pdf("hello")),
    ]
}

#[test]
fn an_unusable_temp_folder_is_a_temp_failure_naming_the_folder_cause_and_remedy() {
    let dir = tempfile::tempdir().unwrap();
    for input in inputs(dir.path()) {
        for temp in unusable_folders(dir.path()) {
            let cause = &temp_folder_text::cause(&temp);
            let output = convert_with_temp(&input, &temp, false);
            let message = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{message}");
            assert!(message.contains(&temp.display().to_string()), "{message}");
            assert!(message.contains(cause), "{message}");
            assert!(message.contains("TMPDIR"), "{message}");
            assert!(message.contains("the staged DOCX package"), "{message}");
            assert!(message.contains("temporary"), "{message}");
            assert!(!message.contains("document-staging"), "{message}");
            assert!(!input.with_extension("docx").exists());
        }
    }
}

#[test]
fn json_carries_the_temp_folder_in_error_fields_and_the_write_failed_kind() {
    let dir = tempfile::tempdir().unwrap();
    for input in inputs(dir.path()) {
        for temp in unusable_folders(dir.path()) {
            let cause = &temp_folder_text::cause(&temp);
            let output = convert_with_temp(&input, &temp, true);
            let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let result = &value["results"][0];
            assert_eq!(result["status"], "failed", "{value}");
            assert_eq!(result["errorKind"], "write-failed", "{value}");
            assert_eq!(
                result["errorFields"]["path"],
                temp_folder_text::reported(&temp),
                "{value}"
            );
            let detail = result["error"].as_str().unwrap();
            assert!(detail.contains(cause), "{detail}");
            assert!(detail.contains("TMPDIR"), "{detail}");
        }
    }
}

#[test]
fn a_usable_temp_folder_still_converts_documents() {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("temp");
    std::fs::create_dir(&temp).unwrap();
    for input in inputs(dir.path()) {
        let output = convert_with_temp(&input, &temp, false);
        assert!(output.status.success(), "{:?}", output.stderr);
        assert!(input.with_extension("docx").is_file());
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
    }
}
