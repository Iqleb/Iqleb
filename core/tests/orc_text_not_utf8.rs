use crate::common;
use crate::common::options::options_for;
use crate::orc_support_files::fixture_path;

use arrow::array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use iqleb_core::{Family, IqlebError, OutputFormat};
use orc_rust::ArrowWriterBuilder;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MARKER: &[u8] = b"QQQQQQQQ";
const INVALID: &[u8] = b"\xff\xfe\xfd\xfc\xff\xfe\xfd\xfc";
const BANNED: [&str; 4] = [
    "Invalid UTF8",
    "Arrow error",
    "probably damaged",
    "External error",
];
const FIXTURES: [(&str, &str); 7] = [
    ("dictionary.orc", "name"),
    ("varchar.orc", "v"),
    ("char.orc", "c"),
    ("nested_list.orc", "tags"),
    ("nested_struct.orc", "person.name"),
    ("nested_key.orc", "pairs"),
    ("nested_value.orc", "pairs"),
];

fn orc_bytes(batches: &[RecordBatch]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut writer = ArrowWriterBuilder::new(&mut bytes, batches[0].schema())
        .try_build()
        .unwrap();
    for batch in batches {
        writer.write(batch).unwrap();
        writer.flush_stripe().unwrap();
    }
    writer.close().unwrap();
    bytes
}

pub(crate) fn spoiled(mut bytes: Vec<u8>) -> Vec<u8> {
    let at = bytes
        .windows(MARKER.len())
        .position(|window| window == MARKER)
        .expect("the marker is not in the file");
    bytes[at..at + MARKER.len()].copy_from_slice(INVALID);
    bytes
}

fn table(columns: Vec<(&str, ArrayRef)>) -> RecordBatch {
    RecordBatch::try_from_iter(columns).unwrap()
}

fn names(marked: Option<usize>) -> ArrayRef {
    Arc::new(StringArray::from_iter_values((0..6).map(|i| {
        if marked == Some(i) {
            "QQQQQQQQ".to_string()
        } else {
            format!("name{i}")
        }
    })))
}

fn ids() -> ArrayRef {
    Arc::new(Int64Array::from_iter_values(0..6))
}

pub(crate) fn assert_refused(error: &IqlebError, path: &Path, column: &str, place: &str) {
    let message = error.to_string();
    let without_column = message.replace(column, "");
    for banned in BANNED {
        assert!(!without_column.contains(banned), "{banned}: {message}");
    }
    assert_eq!(
        message,
        format!(
            "Failed while reading '{}': column '{column}' holds a string that isn't valid UTF-8{place}. Iqleb doesn't replace bytes; have the file's writer store the text as UTF-8 and try again",
            path.display()
        )
    );
    assert_eq!(error.kind(), "read-failed");
    let fields = error.fields();
    assert!(fields.contains(&("detailTag", "column-text-not-utf8".to_string())));
    assert!(fields.contains(&("column", column.to_string())));
}

pub(crate) fn assert_every_command_refuses(path: &Path, column: &str, place: &str) {
    for to in OutputFormat::ALL
        .into_iter()
        .filter(|to| to.family() == Family::Tabular && !to.is_geodata())
    {
        let options = options_for(to);
        let output = path.with_extension(format!("out.{}", to.extension()));
        let error =
            iqleb_core::convert(path, &output, &options, |_| {}).expect_err("the file is refused");
        assert_refused(&error, path, column, place);
        assert!(!output.exists());
    }
    assert_refused(
        &iqleb_core::inspect(path, None).unwrap_err(),
        path,
        column,
        place,
    );
}

fn refuses(dir: &Path, name: &str, batches: &[RecordBatch], column: &str, place: &str) {
    let path = common::write_file(dir, name, spoiled(orc_bytes(batches)));
    assert_every_command_refuses(&path, column, place);
}

#[test]
fn an_orc_string_that_is_not_utf8_names_its_column() {
    let dir = tempfile::tempdir().unwrap();
    let batch = table(vec![("id", ids()), ("name", names(Some(3)))]);
    refuses(dir.path(), "bad.orc", &[batch], "name", " (stripe 0)");
}

#[test]
fn the_first_bad_column_in_file_order_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let batch = table(vec![
        ("a", names(None)),
        ("b", names(Some(0))),
        ("c", names(None)),
    ]);
    refuses(dir.path(), "second.orc", &[batch], "b", " (stripe 0)");
}

#[test]
fn a_bad_string_after_nulls_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let values = StringArray::from(vec![None, None, Some("QQQQQQQQ"), None]);
    let batch = table(vec![("id", ids().slice(0, 4)), ("name", Arc::new(values))]);
    refuses(dir.path(), "nulls.orc", &[batch], "name", " (stripe 0)");
}

#[test]
fn a_bad_string_in_a_later_stripe_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let first = table(vec![("id", ids()), ("name", names(None))]);
    let second = table(vec![("id", ids()), ("name", names(Some(4)))]);
    refuses(
        dir.path(),
        "stripes.orc",
        &[first, second],
        "name",
        " (stripe 1)",
    );
}

#[test]
fn a_bad_string_in_a_column_whose_name_quotes_the_library_is_named() {
    let dir = tempfile::tempdir().unwrap();
    for (index, column) in ["Invalid UTF8", "Encountered non UTF-8 data"]
        .into_iter()
        .enumerate()
    {
        let batch = table(vec![("id", ids()), (column, names(Some(2)))]);
        refuses(
            dir.path(),
            &format!("quoted{index}.orc"),
            &[batch],
            column,
            " (stripe 0)",
        );
    }
}

#[test]
fn a_bad_string_is_named_when_an_earlier_column_fails_later_for_another_reason() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 9_000_i64;
    let numbers: Int64Array = (0..rows)
        .map(|i| Some(i.wrapping_mul(6_364_136_223_846_793_005)))
        .collect();
    let words = StringArray::from_iter_values((0..rows).map(|i| {
        if i == 0 {
            "QQQQQQQQ".to_string()
        } else {
            format!("w{i}")
        }
    }));
    let batch = table(vec![("n", Arc::new(numbers)), ("s", Arc::new(words))]);
    let intact = orc_bytes(&[batch]);
    let path = common::write_file(dir.path(), "late.orc", &intact);
    let second_batch = 3 + 8_192 * 8;
    let found = (second_batch..second_batch + 4_200).find_map(|at| {
        let mut bytes = intact.clone();
        bytes[at] = 0xff;
        std::fs::write(&path, &bytes).unwrap();
        let options = options_for(OutputFormat::Csv);
        iqleb_core::convert(&path, &path.with_extension("csv"), &options, |_| {})
            .err()
            .map(|error| (bytes, error.kind()))
    });
    let (bytes, kind) = found.expect("no byte of the numbers stream breaks decoding");
    assert_ne!(kind, "read-failed");
    std::fs::write(&path, spoiled(bytes)).unwrap();
    assert_every_command_refuses(&path, "s", " (stripe 0)");
}

#[test]
fn bad_strings_in_dictionary_char_varchar_and_nested_columns_are_named() {
    let dir = tempfile::tempdir().unwrap();
    for (name, column) in FIXTURES {
        let bytes = std::fs::read(fixture_path("orc-invalid-text", name)).unwrap();
        let path = common::write_file(dir.path(), name, spoiled(bytes));
        assert_every_command_refuses(&path, column, " (stripe 0)");
    }
}

#[test]
fn orc_files_whose_strings_are_utf8_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let batch = table(vec![("id", ids()), ("name", names(Some(3)))]);
    let quoted = table(vec![("id", ids()), ("Invalid UTF8", names(Some(3)))]);
    let mut paths: Vec<PathBuf> = vec![
        common::write_file(dir.path(), "fine.orc", orc_bytes(&[batch])),
        common::write_file(dir.path(), "quoted.orc", orc_bytes(&[quoted])),
    ];
    for (name, _) in FIXTURES {
        let source = fixture_path("orc-invalid-text", name);
        paths.push(common::write_file(
            dir.path(),
            name,
            std::fs::read(source).unwrap(),
        ));
    }
    for path in paths {
        let out = common::convert_to(&path, OutputFormat::Csv);
        assert!(std::fs::read_to_string(out).unwrap().contains("QQQQQQQQ"));
    }
}
