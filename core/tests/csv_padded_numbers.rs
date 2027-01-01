use crate::common::options::options_for;
use crate::common::{inspect, write_file};
use iqleb_core::{convert, OutputFormat};
use std::path::Path;

const SAMPLE: usize = 10_000;

struct Read {
    ui_type: String,
    values: Vec<serde_json::Value>,
    notes: usize,
}

fn read(dir: &Path, text: String) -> Read {
    let input = write_file(dir, "p.csv", text);
    let output = dir.join("p.jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    let values = std::fs::read_to_string(&output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["v"].clone())
        .collect();
    Read {
        ui_type: inspect(&input).columns[0].ui_type.to_string(),
        values,
        notes: report.notes.len(),
    }
}

fn column(cells: &[&str]) -> String {
    format!("v\n{}\n", cells.join("\n"))
}

#[test]
fn space_and_tab_padded_integers_read_as_integers() {
    let dir = tempfile::tempdir().unwrap();
    for cells in [
        [" 2", " 4"],
        ["2  ", "4  "],
        ["\t2", "\t4"],
        [" 2 ", "\t4\t"],
        ["2", " 4"],
    ] {
        let found = read(dir.path(), column(&cells));
        assert_eq!(found.ui_type, "integer", "{cells:?}");
        assert_eq!(found.values, [2, 4], "{cells:?}");
        assert_eq!(found.notes, 0, "{cells:?}");
    }
}

#[test]
fn space_and_tab_padded_floats_read_as_floats() {
    let dir = tempfile::tempdir().unwrap();
    for cells in [
        [" 2.5", " .5"],
        ["2.5  ", ".5  "],
        ["\t2.5", "\t.5"],
        [" 5.", " 1e3"],
        [" 2", " 0.5"],
    ] {
        let found = read(dir.path(), column(&cells));
        assert_eq!(found.ui_type, "float", "{cells:?}");
        assert_eq!(found.notes, 0, "{cells:?}");
    }
    let found = read(dir.path(), column(&[" 2.5", "\t.5 "]));
    assert_eq!(found.values, [2.5, 0.5]);
}

#[test]
fn a_padded_number_has_one_type_and_value_in_the_sample_and_after_it() {
    let dir = tempfile::tempdir().unwrap();
    for (body, padded, value) in [("1", " 7 ", 7.0), ("1.5", "\t.5", 0.5)] {
        let early = read(dir.path(), column(&[padded, body, body]));
        let mut text = String::from("v\n");
        for _ in 0..SAMPLE {
            text.push_str(body);
            text.push('\n');
        }
        text.push_str(padded);
        text.push('\n');
        let late = read(dir.path(), text);
        assert_eq!(early.ui_type, late.ui_type, "{padded:?}");
        assert_eq!(early.notes, 0, "{padded:?}");
        assert_eq!(late.notes, 0, "{padded:?}");
        assert_eq!(early.values[0], value, "{padded:?}");
        assert_eq!(late.values[SAMPLE], value, "{padded:?}");
    }
}

#[test]
fn padding_that_is_not_ascii_space_or_tab_or_not_a_number_stays_text() {
    let dir = tempfile::tempdir().unwrap();
    for cells in [
        ["\u{a0}7", "8"],
        ["\u{2003}7", "8"],
        ["   ", "4"],
        [" abc", "  def "],
        [" true", " false"],
        [" 2024-01-02", " 2024-03-04"],
        [" 2024-01-02 03:04:05", " 2024-03-04 05:06:07"],
        [" 007", "8"],
        [" +7", "8"],
        [" 1 2", "3"],
    ] {
        let found = read(dir.path(), column(&cells));
        assert_eq!(found.ui_type, "string", "{cells:?}");
        assert_eq!(found.values, cells, "{cells:?}");
    }
}
