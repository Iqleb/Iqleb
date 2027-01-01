use crate::common;

use common::write_file;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::Path;

const LIMIT: usize = 4_096;
const TEXT_NOTE: &str = "Changed column types: o nested -> JSON text";
const MEMBERS_NOTE: &str =
    "Lost detail in columns: o nested -> members missing from some objects are written as null";

fn run(input: &Path, to: OutputFormat) -> (String, Vec<String>) {
    let output = input.with_extension(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let result = convert(input, &output, &options, |_| {}).expect("conversion should succeed");
    let bytes = std::fs::read(&output).unwrap_or_default();
    (String::from_utf8_lossy(&bytes).into_owned(), result.notes)
}

fn distinct_rows(rows: usize) -> String {
    (0..rows)
        .map(|i| format!("{{\"o\":{{\"key{i}\":{i}}}}}\n"))
        .collect()
}

fn one_object(depth_two: bool, members: usize) -> String {
    let body = (0..members)
        .map(|i| format!("\"k{i}\":{i}"))
        .collect::<Vec<_>>()
        .join(",");
    if depth_two {
        format!("[{{\"o\":{{\"p\":{{{body}}}}}}}]")
    } else {
        format!("[{{\"o\":{{{body}}}}}]")
    }
}

#[test]
fn distinct_member_names_beyond_the_bound_fall_back_to_json_text() {
    let dir = tempfile::tempdir().unwrap();
    let rows = LIMIT + 104;
    let jsonl = write_file(dir.path(), "d.jsonl", distinct_rows(rows));
    let array = write_file(
        dir.path(),
        "d.json",
        format!("[{}]", distinct_rows(rows).trim_end().replace('\n', ",")),
    );
    for input in [&jsonl, &array] {
        for to in [OutputFormat::Csv, OutputFormat::Parquet] {
            let (text, notes) = run(input, to);
            assert_eq!(notes.len(), 1, "{input:?} {to:?}: {notes:?}");
            assert!(notes[0].starts_with(TEXT_NOTE), "{notes:?}");
            if to == OutputFormat::Csv {
                assert!(text.contains("\"{\"\"key0\"\":0}\""), "{input:?}");
                assert!(text.contains(&format!("key{}", rows - 1)), "{input:?}");
                assert_eq!(text.lines().count(), rows + 1, "{input:?}");
            }
        }
    }
}

#[test]
fn a_list_of_objects_with_distinct_names_beyond_the_bound_falls_back_to_json_text() {
    let items = (0..LIMIT + 104)
        .map(|i| format!("{{\"k{i}\":{i}}}"))
        .collect::<Vec<_>>()
        .join(",");
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "l.json", format!("[{{\"o\":[{items}]}}]"));
    let (text, notes) = run(&input, OutputFormat::Csv);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with(TEXT_NOTE), "{notes:?}");
    assert!(text.contains("{\"\"k0\"\":0}"));
}

#[test]
fn one_object_with_members_beyond_the_bound_falls_back_to_json_text() {
    let dir = tempfile::tempdir().unwrap();
    for depth_two in [false, true] {
        let input = write_file(dir.path(), "w.json", one_object(depth_two, LIMIT + 1));
        let (text, notes) = run(&input, OutputFormat::Csv);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].starts_with(TEXT_NOTE), "{notes:?}");
        assert!(text.contains(&format!("k{LIMIT}")));
    }
}

#[test]
fn distinct_member_names_up_to_the_bound_stay_a_struct() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "s.jsonl", distinct_rows(LIMIT));
    let (text, notes) = run(&input, OutputFormat::Csv);
    assert_eq!(notes, [MEMBERS_NOTE]);
    assert_eq!(text.lines().count(), LIMIT + 1);
    let single = write_file(dir.path(), "s.json", one_object(false, LIMIT));
    let (_, notes) = run(&single, OutputFormat::Csv);
    assert!(notes.is_empty(), "{notes:?}");
}
