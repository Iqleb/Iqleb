use super::support::*;
use iqleb_core::OnExisting;
use std::path::PathBuf;

#[test]
fn converts_between_verbatim_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    assert!(dir.to_string_lossy().starts_with(r"\\?\"));
    let input = csv_in(&dir);
    let output = dir.join("data.jsonl");

    to_jsonl(&input, &output, OnExisting::Preserve).unwrap();

    assert_eq!(std::fs::read_to_string(&output).unwrap(), JSONL);
    assert_eq!(entries(&dir), ["data.csv", "data.jsonl"]);
}

#[test]
fn converts_between_verbatim_paths_past_max_path() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = long_dir(&tmp.path().canonicalize().unwrap());
    let input = csv_in(&dir);
    let output = dir.join("data.jsonl");

    to_jsonl(&input, &output, OnExisting::Preserve).unwrap();

    assert_eq!(std::fs::read_to_string(&output).unwrap(), JSONL);
}

#[test]
fn preserve_sees_a_plain_output_through_its_verbatim_spelling() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());
    let plain = tmp.path().join("data.jsonl");
    std::fs::write(&plain, KEPT).unwrap();
    let verbatim = tmp.path().canonicalize().unwrap().join("data.jsonl");

    let error = to_jsonl(&input, &verbatim, OnExisting::Preserve).unwrap_err();

    assert!(error.is_destination_occupied(), "{error}");
    assert_eq!(std::fs::read(&plain).unwrap(), KEPT);
}

#[test]
fn converts_through_a_device_namespace_drive_path() {
    let tmp = tempfile::tempdir().unwrap();
    csv_in(tmp.path());
    let device = PathBuf::from(format!(r"\\.\{}", tmp.path().display()));

    to_jsonl(
        &device.join("data.csv"),
        &device.join("data.jsonl"),
        OnExisting::Preserve,
    )
    .unwrap();

    assert_eq!(
        std::fs::read_to_string(tmp.path().join("data.jsonl")).unwrap(),
        JSONL
    );
}

#[test]
fn refuses_a_device_namespace_output_that_names_a_device() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());

    for device in [r"\\.\NUL", r"\\.\nul", r"\\?\NUL", r"\\.\CON"] {
        let error = to_jsonl(&input, &PathBuf::from(device), OnExisting::Replace)
            .expect_err(&format!("{device} is a device, not a file"));
        assert_eq!(error.kind(), "write-failed", "{device}: {error}");
    }
    assert_eq!(entries(tmp.path()), ["data.csv"]);
}
