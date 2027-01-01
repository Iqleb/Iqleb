use crate::common::cut_file::{assert_ends_early, refusals, tag};
use iqleb_core::{ConvertOptions, OutputFormat};

const LINES: [&str; 3] = [
    "{\"a\":1,\"s\":\"x\",\"f\":1.5}",
    "{\"a\":22,\"s\":\"yy\",\"f\":null}",
    "{\"a\":333,\"s\":\"zzz\",\"f\":true}",
];

fn converted_rows(path: &std::path::Path) -> u64 {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let output = path.with_extension("out.csv");
    iqleb_core::convert(path, &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(output).unwrap().lines().count() as u64 - 1
}

#[test]
fn a_jsonl_file_cut_inside_its_last_record_ends_early() {
    let dir = tempfile::tempdir().unwrap();
    let head = format!("{}\n{}\n", LINES[0], LINES[1]);
    let path = dir.path().join("cut.jsonl");
    for kept in 1..LINES[2].len() {
        std::fs::write(&path, format!("{head}{}", &LINES[2][..kept])).unwrap();
        assert_ends_early(&path, &format!("kept {kept} bytes of the last record"));
    }
}

#[test]
fn a_jsonl_file_cut_inside_a_single_record_ends_early() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("one.jsonl");
    for kept in 1..LINES[0].len() {
        std::fs::write(&path, &LINES[0][..kept]).unwrap();
        assert_ends_early(&path, &format!("kept {kept}"));
    }
}

#[test]
fn a_jsonl_file_cut_at_a_record_boundary_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("boundary.jsonl");
    for (body, rows) in [
        (format!("{}\n{}\n", LINES[0], LINES[1]), 2),
        (format!("{}\n{}", LINES[0], LINES[1]), 2),
        (format!("{}\n{}\n{}", LINES[0], LINES[1], LINES[2]), 3),
    ] {
        std::fs::write(&path, &body).unwrap();
        assert_eq!(converted_rows(&path), rows, "{body:?}");
    }
}

#[test]
fn a_damaged_jsonl_line_that_a_newline_follows_keeps_its_own_message() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("damaged.jsonl");
    for body in [
        format!("{}\n{{\"a\":\n{}\n", LINES[0], LINES[2]),
        format!("{}\n{{\"a\":\"yy\n{}\n", LINES[0], LINES[2]),
        format!("{}\n{{\"a\":1 2}}", LINES[0]),
        format!("{}\n{{\"a\":}}", LINES[0]),
    ] {
        std::fs::write(&path, &body).unwrap();
        let errors = refusals(&path);
        assert_eq!(errors.len(), 2, "{body:?}");
        for error in errors {
            assert_eq!(tag(&error), "jsonl-line-not-json", "{body:?}: {error}");
        }
    }
}
