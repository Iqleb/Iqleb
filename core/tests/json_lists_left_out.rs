use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat};

const API: &str = r#"{"meta":[{"k":1},{"k":2},{"k":3}],"orders":[{"o":1}],"customers":[{"c":1}]}"#;

fn input(dir: &Path, text: &str) -> PathBuf {
    let path = dir.join("api.json");
    std::fs::write(&path, text).unwrap();
    path
}

fn csv(input: &Path, fail_on_loss: bool) -> Result<ConvertReport, IqlebError> {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss,
        ..ConvertOptions::default()
    };
    convert(input, &input.with_extension("csv"), &options, |_| {})
}

fn left_out(text: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let report = csv(&input(dir.path(), text), false).unwrap();
    let notes = report.notes.into_iter();
    notes.filter(|note| note.starts_with("Left out")).collect()
}

fn object(names: impl IntoIterator<Item = String>) -> String {
    let members: Vec<String> = names
        .into_iter()
        .map(|name| format!(r#""{name}":[{{"v":1}}]"#))
        .collect();
    format!("{{{}}}", members.join(","))
}

#[test]
fn the_other_lists_of_an_object_are_counted_and_named() {
    assert_eq!(
        left_out(API),
        ["Left out 2 other arrays of objects ('orders', 'customers'): Iqleb reads one array from a JSON file."]
    );
    assert_eq!(
        left_out(r#"{"small":[{"a":1}],"large":[{"b":1},{"b":2}]}"#),
        ["Left out 1 other array of objects ('small'): Iqleb reads one array from a JSON file."]
    );
}

#[test]
fn only_the_first_twelve_names_are_listed_and_a_long_one_is_cut() {
    let notes = left_out(&object((0..=14).map(|i| format!("list{i}"))));
    let names: Vec<String> = (1..=12).map(|i| format!("'list{i}'")).collect();
    let expected = format!(
        "Left out 14 other arrays of objects ({}, and 2 more): Iqleb reads one array from a JSON file.",
        names.join(", ")
    );
    assert_eq!(notes, [expected]);
    let notes = left_out(&object(["first".to_string(), "n".repeat(5000)]));
    assert!(notes[0].contains(&format!("('{}…')", "n".repeat(40))));
}

#[test]
fn a_largest_list_past_the_listed_names_leaves_the_first_twelve() {
    let text = object((0..=14).map(|i| format!("list{i}")));
    let largest = r#""list14":[{"v":1},{"v":2}]"#;
    let notes = left_out(&text.replace(r#""list14":[{"v":1}]"#, largest));
    let names: Vec<String> = (0..12).map(|i| format!("'list{i}'")).collect();
    let expected = format!(
        "Left out 14 other arrays of objects ({}, and 2 more): Iqleb reads one array from a JSON file.",
        names.join(", ")
    );
    assert_eq!(notes, [expected]);
}

#[test]
fn fail_on_loss_refuses_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = input(dir.path(), API);
    let error = csv(&input, true).unwrap_err().to_string();
    assert!(error.contains("jsonListsLeftOut"), "{error}");
    assert!(!input.with_extension("csv").exists());
}

#[test]
fn an_object_with_one_list_of_objects_still_passes() {
    for text in [
        r#"{"rows":[{"a":1}]}"#,
        r#"{"page":1,"meta":{"k":[{"x":1}]},"none":[],"tags":["a"],"rows":[{"a":1}]}"#,
        r#"[{"a":1}]"#,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let report = csv(&input(dir.path(), text), true).unwrap();
        assert_eq!(report.rows, 1);
        assert!(left_out(text).is_empty(), "{text}");
    }
}
