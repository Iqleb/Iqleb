use super::support::*;
use iqleb_core::OnExisting;

#[test]
fn converts_between_two_directories_past_max_path() {
    let tmp = tempfile::tempdir().unwrap();
    let source = long_dir(&tmp.path().join("source"));
    let target = long_dir(&tmp.path().join("target"));
    let input = csv_in(&source);
    let output = target.join("data.jsonl");
    assert!(output.as_os_str().len() > 260);

    to_jsonl(&input, &output, OnExisting::Preserve).unwrap();

    assert_eq!(std::fs::read_to_string(&output).unwrap(), JSONL);
    assert_eq!(entries(&target), ["data.jsonl"]);
}

#[test]
fn preserve_keeps_an_existing_output_past_max_path() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = long_dir(tmp.path());
    let input = csv_in(&dir);
    let output = dir.join("data.jsonl");
    std::fs::write(&output, KEPT).unwrap();

    let error = to_jsonl(&input, &output, OnExisting::Preserve).unwrap_err();

    assert!(error.is_destination_occupied(), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), KEPT);
    assert_eq!(entries(&dir), ["data.csv", "data.jsonl"]);
}

#[test]
fn refuses_an_output_that_is_the_input_past_max_path() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = long_dir(tmp.path());
    let input = csv_in(&dir);

    let error = to_jsonl(&input, &input, OnExisting::Replace).unwrap_err();

    assert_eq!(error.kind(), "output-is-input", "{error}");
    assert_eq!(std::fs::read_to_string(&input).unwrap(), CSV);
    assert_eq!(entries(&dir), ["data.csv"]);
}
