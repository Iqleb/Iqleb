use super::support::*;
use iqleb_core::OnExisting;
use std::path::PathBuf;

const TRAILERS: [&str; 4] = [".", " ", ". .", "..."];

#[test]
fn writes_a_dotted_or_spaced_output_under_the_name_windows_keeps() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());

    for trailer in TRAILERS {
        let output = PathBuf::from(format!(
            "{}{trailer}",
            tmp.path().join("data.jsonl").display()
        ));
        to_jsonl(&input, &output, OnExisting::Preserve).unwrap();
        assert_eq!(
            entries(tmp.path()),
            ["data.csv", "data.jsonl"],
            "{trailer:?}"
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("data.jsonl")).unwrap(),
            JSONL
        );
        std::fs::remove_file(tmp.path().join("data.jsonl")).unwrap();
    }
}

#[test]
fn preserve_sees_the_file_a_dotted_or_spaced_output_aliases() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());
    let existing = tmp.path().join("data.jsonl");
    std::fs::write(&existing, KEPT).unwrap();

    for trailer in TRAILERS {
        let output = PathBuf::from(format!("{}{trailer}", existing.display()));
        let error = to_jsonl(&input, &output, OnExisting::Preserve).unwrap_err();
        assert!(error.is_destination_occupied(), "{trailer:?}: {error}");
        assert_eq!(std::fs::read(&existing).unwrap(), KEPT);
    }
    assert_eq!(entries(tmp.path()), ["data.csv", "data.jsonl"]);
}

#[test]
fn converts_a_file_whose_directory_ends_in_a_space_through_a_verbatim_path() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let dir = PathBuf::from(format!("{}\\folder ", root.display()));
    std::fs::create_dir(&dir).unwrap();
    let input = csv_in(&dir);

    to_jsonl(&input, &dir.join("data.jsonl"), OnExisting::Preserve).unwrap();

    assert_eq!(entries(&dir), ["data.csv", "data.jsonl"]);
    assert_eq!(entries(&root), ["folder "]);
}
