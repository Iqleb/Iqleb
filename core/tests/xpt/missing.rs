use iqleb_core::{NoteKind, OutputFormat};

use super::support::{convert_file, numeric, single, write};

fn cell(first: u8, width: usize) -> Vec<u8> {
    let mut cell = vec![0; width];
    cell[0] = first;
    cell
}

#[test]
fn every_special_missing_value_reads_as_null_and_is_counted_by_kind() {
    let mut firsts = vec![b'.', b'.', b'_'];
    firsts.extend(b'A'..=b'Z');
    firsts.push(b'Z');
    let mut rows: Vec<Vec<Vec<u8>>> = firsts.iter().map(|first| vec![cell(*first, 8)]).collect();
    rows.push(vec![vec![0x41, 0x18, 0, 0, 0, 0, 0, 0]]);
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "missing.xpt",
        &single(vec![numeric("x", 8)], rows),
    );
    let (output, report) = convert_file(&input, OutputFormat::Csv).unwrap();
    let csv = std::fs::read_to_string(output).unwrap();
    assert_eq!(csv, format!("x\n{}1.5\n", "\"\"\n".repeat(firsts.len())));
    let note = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::StatisticalFileReport)
        .unwrap();
    assert_eq!(note.count, Some(firsts.len() as u64));
    let text = report.notes.join("\n");
    let expected_kinds = format!(
        "missing values read as null: . 2, ._ 1, {}, .Z 2",
        (b'A'..=b'Y')
            .map(|letter| format!(".{} 1", char::from(letter)))
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert!(text.contains(&expected_kinds), "{text}");
}

#[test]
fn a_tag_followed_by_data_is_a_number_and_a_lowercase_tag_is_not_a_tag() {
    let rows = [
        vec![vec![b'.', 0, 0, 0, 0, 0, 0, 1]],
        vec![vec![b'a', 0, 0, 0, 0, 0, 0, 0]],
        vec![vec![b'_', 0, 0]],
    ];
    let dir = tempfile::tempdir().unwrap();
    let wide = write(
        dir.path(),
        "wide.xpt",
        &single(vec![numeric("x", 8)], rows[..2].to_vec()),
    );
    let (output, _) = convert_file(&wide, OutputFormat::Csv).unwrap();
    let csv = std::fs::read_to_string(output).unwrap();
    let values: Vec<f64> = csv
        .lines()
        .skip(1)
        .map(|line| line.parse().unwrap())
        .collect();
    assert_eq!(values[1], 0.0);
    assert!(values[0] > 0.0 && values[0] < 1e-20);
    let narrow = write(
        dir.path(),
        "narrow.xpt",
        &single(vec![numeric("x", 3)], rows[2..].to_vec()),
    );
    let (output, report) = convert_file(&narrow, OutputFormat::Csv).unwrap();
    assert_eq!(std::fs::read_to_string(output).unwrap(), "x\n\"\"\n");
    assert!(report.notes.join("\n").contains("._ 1"));
}

#[test]
fn a_file_without_missing_values_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![vec![vec![0x41, 0x10, 0, 0, 0, 0, 0, 0]]];
    let input = write(dir.path(), "none.xpt", &single(vec![numeric("x", 8)], rows));
    let (_, report) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert!(report.notes.join("\n").contains("no missing values"));
}
