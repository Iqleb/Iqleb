use crate::temp_folder_text;

use crate::common::{core_fixture, iqleb, write_file};
use std::path::{Path, PathBuf};

fn fixture() -> Vec<u8> {
    std::fs::read(core_fixture("error-cells/errors.xlsb")).unwrap()
}

fn run(args: &[&str], input: &Path, temp: &Path) -> std::process::Output {
    iqleb()
        .args(args)
        .arg(input)
        .env("TMPDIR", temp)
        .env("TMP", temp)
        .env("TEMP", temp)
        .output()
        .expect("run iqleb")
}

fn unusable_folders(dir: &Path) -> [PathBuf; 2] {
    [
        dir.join("no-such-temp-folder"),
        write_file(dir, "temp-is-a-file", b"x"),
    ]
}

#[test]
fn an_unusable_temp_folder_is_a_temp_failure_naming_the_folder_cause_and_remedy() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "errors.xlsb", fixture());
    for temp in unusable_folders(dir.path()) {
        let cause = &temp_folder_text::cause(&temp);
        for args in [
            &["convert", "--to", "csv", "--overwrite"][..],
            &["convert", "--to", "csv", "--sheet", "all", "--overwrite"][..],
            &["inspect"][..],
        ] {
            let output = run(args, &input, &temp);
            let message = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{args:?} {message}");
            assert!(message.contains("Failed while writing"), "{message}");
            assert!(message.contains(&temp.display().to_string()), "{message}");
            assert!(message.contains(cause), "{message}");
            assert!(message.contains("TMPDIR"), "{message}");
            assert!(message.contains("integer cell table"), "{message}");
            assert!(!message.contains("Failed while reading"), "{message}");
        }
    }
}

#[test]
fn json_carries_the_temp_folder_and_the_write_failed_kind() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "errors.xlsb", fixture());
    for temp in unusable_folders(dir.path()) {
        let cause = &temp_folder_text::cause(&temp);
        let output = run(
            &["convert", "--json", "--to", "csv", "--overwrite"],
            &input,
            &temp,
        );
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

#[test]
fn a_corrupt_xlsb_with_a_usable_temp_folder_keeps_its_read_failure() {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("temp");
    std::fs::create_dir(&temp).unwrap();
    let bytes = fixture();
    let corrupt = write_file(dir.path(), "corrupt.xlsb", &bytes[..bytes.len() / 2]);
    for args in [&["convert", "--to", "csv"][..], &["inspect"][..]] {
        let output = run(args, &corrupt, &temp);
        let message = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{message}");
        assert!(message.contains("corrupt.xlsb"), "{message}");
        assert!(!message.contains("TMPDIR"), "{message}");
        assert!(!message.contains("temporary"), "{message}");
    }
}

const SHEET_DATA_START: usize = 1614;
const SHARED_STRINGS_DATA_START: usize = 4223;

fn damaged(dir: &Path, part_start: usize, offsets: &[usize]) -> Vec<PathBuf> {
    offsets
        .iter()
        .map(|offset| {
            let mut bytes = fixture();
            bytes[part_start + offset] ^= 0xFF;
            write_file(dir, &format!("damaged-{part_start}-{offset}.xlsb"), bytes)
        })
        .collect()
}

fn assert_read_failures_whatever_the_temp_folder_is(inputs: &[PathBuf], dir: &Path) {
    let usable = dir.join("temp");
    std::fs::create_dir(&usable).unwrap();
    for input in inputs {
        for temp in [usable.clone(), dir.join("no-such-temp-folder")] {
            for args in [&["convert", "--to", "csv"][..], &["inspect"][..]] {
                let output = run(args, input, &temp);
                let message = String::from_utf8_lossy(&output.stderr);
                assert_eq!(output.status.code(), Some(1), "{message}");
                assert!(
                    message.contains("Failed while reading")
                        || message.contains("it is probably damaged"),
                    "{message}"
                );
                assert!(!message.contains("TMPDIR"), "{message}");
                assert!(!message.contains("temporary"), "{message}");
            }
        }
    }
}

#[test]
fn a_damaged_sheet_is_a_read_failure_whatever_the_temp_folder_is() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = damaged(dir.path(), SHEET_DATA_START, &[100, 200]);
    assert_read_failures_whatever_the_temp_folder_is(&inputs, dir.path());
}

#[test]
fn a_damaged_shared_strings_part_is_a_read_failure_whatever_the_temp_folder_is() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = damaged(dir.path(), SHARED_STRINGS_DATA_START, &[10, 20, 40]);
    assert_read_failures_whatever_the_temp_folder_is(&inputs, dir.path());
}

#[test]
fn a_usable_temp_folder_still_converts_and_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("temp");
    std::fs::create_dir(&temp).unwrap();
    let input = write_file(dir.path(), "errors.xlsb", fixture());
    let output = run(&["convert", "--to", "csv"], &input, &temp);
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(input.with_extension("csv").is_file());
    assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
    let output = run(&["inspect"], &input, &temp);
    assert!(output.status.success(), "{:?}", output.stderr);
}
