use super::support::*;
use iqleb_core::OnExisting;

#[test]
fn replace_overwrites_and_preserve_keeps_an_existing_output() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());
    let output = tmp.path().join("data.jsonl");
    std::fs::write(&output, KEPT).unwrap();

    let error = to_jsonl(&input, &output, OnExisting::Preserve).unwrap_err();
    assert!(error.is_destination_occupied(), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), KEPT);

    to_jsonl(&input, &output, OnExisting::Replace).unwrap();
    assert_eq!(std::fs::read_to_string(&output).unwrap(), JSONL);
    assert_eq!(entries(tmp.path()), ["data.csv", "data.jsonl"]);
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn preserve_sees_an_existing_output_spelled_in_another_case() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());
    std::fs::write(tmp.path().join("DATA.JSONL"), KEPT).unwrap();

    let error = to_jsonl(&input, &tmp.path().join("data.jsonl"), OnExisting::Preserve).unwrap_err();

    assert!(error.is_destination_occupied(), "{error}");
    assert_eq!(std::fs::read(tmp.path().join("DATA.JSONL")).unwrap(), KEPT);
    assert_eq!(entries(tmp.path()), ["DATA.JSONL", "data.csv"]);
}

#[test]
fn replacing_a_hard_link_to_the_input_leaves_the_input_intact() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("data.csv");
    std::fs::write(&input, "a,b\n1,2\n3,4\n").unwrap();
    let output = tmp.path().join("copy.jsonl");
    std::fs::hard_link(&input, &output).unwrap();

    to_jsonl(&input, &output, OnExisting::Replace).unwrap();

    assert_eq!(std::fs::read_to_string(&input).unwrap(), "a,b\n1,2\n3,4\n");
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "{\"a\":1,\"b\":2}\n{\"a\":3,\"b\":4}\n"
    );
}

#[cfg(windows)]
#[test]
fn replace_refuses_a_read_only_existing_output_and_keeps_it() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());
    let output = tmp.path().join("data.jsonl");
    std::fs::write(&output, KEPT).unwrap();
    let mut permissions = std::fs::metadata(&output).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&output, permissions.clone()).unwrap();

    let result = to_jsonl(&input, &output, OnExisting::Replace);
    let kept = std::fs::read(&output).unwrap();
    let names = entries(tmp.path());
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&output, permissions).unwrap();

    let error = result.unwrap_err();
    assert_eq!(error.kind(), "write-failed", "{error}");
    assert!(error.to_string().contains("data.jsonl"), "{error}");
    assert_eq!(kept, KEPT);
    assert_eq!(names, ["data.csv", "data.jsonl"]);
}
