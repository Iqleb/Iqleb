use super::*;
use crate::known_inputs::InputLookup;

fn lookup(known: &KnownInputs, path: &Path) -> InputLookup {
    known.lookup(&path.display().to_string())
}

#[test]
fn inspecting_a_file_records_it_as_an_input_of_this_session() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("orders.csv");
    std::fs::write(&file, b"id,name\n1,Ada\n").unwrap();
    let known = KnownInputs::default();

    inspect_recorded(&known, &file, None, &CsvOptions::default()).expect("inspect");

    assert_eq!(lookup(&known, &file), InputLookup::Known);
}

#[test]
fn a_damaged_file_of_a_readable_type_is_still_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("orders.parquet");
    std::fs::write(&file, b"hello").unwrap();
    let known = KnownInputs::default();

    assert!(inspect_recorded(&known, &file, None, &CsvOptions::default()).is_err());

    assert_eq!(lookup(&known, &file), InputLookup::Known);
}

#[test]
fn a_file_of_a_type_iqleb_does_not_read_is_never_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("setup.exe");
    std::fs::write(&file, b"hello").unwrap();
    let known = KnownInputs::default();

    assert!(inspect_recorded(&known, &file, None, &CsvOptions::default()).is_err());

    assert_eq!(lookup(&known, &file), InputLookup::Unknown);
}

#[test]
fn a_folder_is_refused_and_never_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let known = KnownInputs::default();

    let error = inspect_recorded(&known, dir.path(), None, &CsvOptions::default()).unwrap_err();

    assert_eq!(error.kind, "input-is-folder");
    assert_eq!(lookup(&known, dir.path()), InputLookup::Unknown);
}
