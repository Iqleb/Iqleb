use crate::common::options::options_for;
use crate::common::unqueued::convert;
use crate::common::write_file;
use iqleb_core::OutputFormat;
use std::path::Path;

const COLUMNS: [(&str, &str); 5] = [
    ("date", "2024-01-01"),
    ("hh:mm timestamp", "2024-01-01 12:34"),
    ("timestamp", "2024-01-01 00:00:00"),
    ("wide integer", "12345"),
    ("signed float", "+2.5"),
];

fn file(dir: &Path, head: &str, rows: usize, stray_row: usize, pad: usize) -> std::path::PathBuf {
    let tail = "x".repeat(pad);
    let mut text = String::from(if pad == 0 { "v\n" } else { "v,p\n" });
    for row in 1..=rows {
        let cell = match row {
            _ if row == stray_row => "abc",
            6 if head == "12345" => "9007199254740993",
            _ => head,
        };
        text.push_str(cell);
        if pad > 0 {
            text.push(',');
            text.push_str(&tail);
        }
        text.push('\n');
    }
    write_file(dir, "sample.csv", text)
}

fn read(input: &Path) -> (Vec<serde_json::Value>, usize) {
    let output = input.with_extension("jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(input, &output, &options, |_| {}).unwrap();
    let rows = std::fs::read_to_string(&output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (rows, report.notes.len())
}

#[test]
fn stray_inside_the_sample_reads_text_without_a_note() {
    for (name, head) in COLUMNS {
        for (rows, stray, pad) in [
            (9100, 9000, 0),
            (9100, 8193, 0),
            (10_010, 10_000, 0),
            (10_010, 4000, 3000),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (out, notes) = read(&file(dir.path(), head, rows, stray, pad));
            assert_eq!(notes, 0, "{name} stray {stray} pad {pad}");
            assert_eq!(out.len(), rows, "{name} stray {stray}");
            assert_eq!(out[stray - 1]["v"], "abc", "{name} stray {stray}");
            assert!(out[0]["v"].is_string(), "{name} stray {stray}");
        }
    }
}

#[test]
fn stray_after_the_sample_widens_with_a_note() {
    for (name, head) in COLUMNS {
        let dir = tempfile::tempdir().unwrap();
        let (out, notes) = read(&file(dir.path(), head, 10_050, 10_001, 0));
        assert_eq!(notes, 1, "{name}");
        assert_eq!(out[10_000]["v"], "abc", "{name}");
        assert!(out[0]["v"].is_string(), "{name}");
    }
}
