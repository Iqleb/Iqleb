use super::support::*;
use crate::common;
use crate::orc_support_files::{copy_to, fixture_path};
use common::inspect;
use std::path::{Path, PathBuf};

const TYPE_CHANGE_NOTE: &str = "Changed column types: d decimal128(10, 2) -> text; f float32 -> float64; ld nested -> JSON text (decimal128(5, 1))";

fn orc_type_change_fixture(dir: &Path, name: &str) -> PathBuf {
    copy_to(dir, &fixture_path("orc-type-changes", name))
}

fn csv_notes_of(path: &Path) -> Vec<String> {
    csv_with_notes(path).1
}

#[test]
fn orc_changed_column_types_are_noted_in_convert_and_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let path = orc_type_change_fixture(dir.path(), "one-stripe.orc");
    assert_eq!(csv_notes_of(&path), [TYPE_CHANGE_NOTE]);
    assert_eq!(inspect(&path).notes, [TYPE_CHANGE_NOTE]);
}

#[test]
fn orc_changed_column_types_note_once_across_stripes() {
    let dir = tempfile::tempdir().unwrap();
    let path = orc_type_change_fixture(dir.path(), "multi-stripe.orc");
    assert_eq!(csv_notes_of(&path), [TYPE_CHANGE_NOTE]);
    assert_eq!(inspect(&path).notes, [TYPE_CHANGE_NOTE]);
}

#[test]
fn orc_without_changed_column_types_has_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.orc");
    write_orc(&path);
    assert!(csv_notes_of(&path).is_empty());
    assert!(inspect(&path).notes.is_empty());
    for name in ["nanoseconds.orc", "pre1970_fraction.orc"] {
        let fixture = orc_timestamp_fixture(dir.path(), name);
        assert!(csv_notes_of(&fixture).is_empty());
        assert!(inspect(&fixture).notes.is_empty());
    }
}

#[test]
fn an_orc_utc_instant_timestamp_adds_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let path = orc_type_change_fixture(dir.path(), "utc-instant.orc");
    assert!(csv_notes_of(&path).is_empty());
    assert!(inspect(&path).notes.is_empty());
}

#[test]
fn nested_orc_timestamp_leaves_add_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let path = orc_type_change_fixture(dir.path(), "nested-timestamps.orc");
    let expected =
        ["Changed column types: f float32 -> float64; ld nested -> JSON text (decimal128(5, 1))"];
    assert_eq!(csv_notes_of(&path), expected);
    assert_eq!(inspect(&path).notes, expected);
}
