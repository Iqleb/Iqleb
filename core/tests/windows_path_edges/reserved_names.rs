use super::support::*;
use iqleb_core::OnExisting;
use std::path::Path;

const DEVICES: [&str; 6] = ["NUL", "CON", "COM1", "nul", "Con", "com1"];
const SUFFIXES: [&str; 10] = [
    "", ".jsonl", ".", " ", ". .", ".jsonl.", ".jsonl ", " .jsonl", ". .jsonl", ".tar.gz",
];

fn windows_creates_a_regular_file(dir: &Path, name: &str) -> bool {
    let before = entries(dir);
    let created = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(name))
        .is_ok();
    let after = entries(dir);
    for added in after.iter().filter(|entry| !before.contains(entry)) {
        std::fs::remove_file(dir.join(added)).unwrap();
    }
    created && after.len() > before.len()
}

#[test]
fn refuses_every_output_name_windows_opens_as_a_device() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());
    let probe = tmp.path().join("probe");
    std::fs::create_dir(&probe).unwrap();

    for device in DEVICES {
        for suffix in SUFFIXES {
            let name = format!("{device}{suffix}");
            if windows_creates_a_regular_file(&probe, &name) {
                continue;
            }
            let output = tmp.path().join(&name);
            let error = to_jsonl(&input, &output, OnExisting::Replace)
                .expect_err(&format!("{name:?} opens a device, so it must be refused"));
            assert_eq!(error.kind(), "write-failed", "{name:?}: {error}");
            assert_eq!(entries(tmp.path()), ["data.csv", "probe"], "{name:?}");
        }
    }
}

#[test]
fn refuses_a_device_named_input_without_writing_an_output() {
    let tmp = tempfile::tempdir().unwrap();

    for name in ["NUL", "NUL.csv", "nul.csv"] {
        let input = tmp.path().join(name);
        let output = tmp.path().join("data.jsonl");
        let result = to_jsonl(&input, &output, OnExisting::Replace);
        assert!(result.is_err(), "{name:?} reads a device, not a file");
        assert!(entries(tmp.path()).is_empty(), "{name:?}");
    }
}

#[test]
fn a_verbatim_reserved_name_is_an_ordinary_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let input = csv_in(&dir);

    for name in ["NUL.jsonl", "COM1.jsonl"] {
        let output = dir.join(name);
        to_jsonl(&input, &output, OnExisting::Preserve).unwrap();
        assert_eq!(std::fs::read_to_string(&output).unwrap(), JSONL);
        std::fs::remove_file(&output).unwrap();
    }
    assert_eq!(entries(&dir), ["data.csv"]);
}
