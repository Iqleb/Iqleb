use iqleb_core::{convert, ConvertOptions, ConvertReport, NoteKind, OutputFormat};
use std::fs;
use std::path::Path;

fn run(dir: &Path, name: &str, body: &str, to: OutputFormat) -> (ConvertReport, Vec<u8>) {
    let input = dir.join(name);
    fs::write(&input, body).unwrap();
    let output = dir.join("out.bin");
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    (report, fs::read(output).unwrap())
}

fn disjoint_lines(rows: usize, keys: usize) -> String {
    (0..rows)
        .map(|i| format!("{{\"k{}\":{i}}}\n", i % keys))
        .collect()
}

fn disjoint_array(rows: usize, keys: usize) -> String {
    let items: Vec<String> = (0..rows)
        .map(|i| format!("{{\"k{}\":{i}}}", i % keys))
        .collect();
    format!("[{}]", items.join(","))
}

fn sparse_notes(report: &ConvertReport) -> Vec<(String, Option<u64>)> {
    report
        .note_details
        .iter()
        .zip(&report.notes)
        .filter(|(detail, _)| detail.kind == NoteKind::SparseColumns)
        .map(|(detail, text)| (text.clone(), detail.count))
        .collect()
}

#[test]
fn jsonl_with_disjoint_keys_notes_the_empty_cells_and_keeps_the_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let (report, csv) = run(
        dir.path(),
        "a.jsonl",
        &disjoint_lines(64, 64),
        OutputFormat::Csv,
    );
    let notes = sparse_notes(&report);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].1, Some(64));
    assert!(notes[0].0.contains("64 columns"), "{}", notes[0].0);
    assert!(notes[0].0.contains("64 of 4,096 cells"), "{}", notes[0].0);
    assert_eq!(csv.iter().filter(|b| **b == b'\n').count(), 65);
}

#[test]
fn json_array_with_disjoint_keys_notes_the_empty_cells() {
    let dir = tempfile::tempdir().unwrap();
    let (report, _) = run(
        dir.path(),
        "a.json",
        &disjoint_array(64, 64),
        OutputFormat::Csv,
    );
    assert_eq!(sparse_notes(&report).len(), 1);
}

#[test]
fn the_note_starts_at_sixteen_columns_with_fifteen_in_sixteen_cells_empty() {
    let dir = tempfile::tempdir().unwrap();
    let (at, _) = run(
        dir.path(),
        "a.jsonl",
        &disjoint_lines(16, 16),
        OutputFormat::Csv,
    );
    assert_eq!(sparse_notes(&at).len(), 1);
    let (fewer, _) = run(
        dir.path(),
        "b.jsonl",
        &disjoint_lines(15, 15),
        OutputFormat::Csv,
    );
    assert!(sparse_notes(&fewer).is_empty());
}

#[test]
fn a_file_with_mostly_filled_cells_adds_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let dense: String = (0..40)
        .map(|i| {
            let fields: Vec<String> = (0..20).map(|k| format!("\"k{k}\":{i}")).collect();
            format!("{{{}}}\n", fields.join(","))
        })
        .collect();
    let (report, _) = run(dir.path(), "a.jsonl", &dense, OutputFormat::Csv);
    assert!(sparse_notes(&report).is_empty());
}
