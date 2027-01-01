use calamine::{open_workbook, Data, Reader, Xlsx};
use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat, TableSplit};
use std::fmt::Write;
use std::num::NonZeroU32;
use std::path::Path;

const HEADER: [&str; 3] = ["id", "city", "amount"];

fn table(rows: usize) -> String {
    let mut text = HEADER.join(",") + "\n";
    for row in 0..rows {
        let _ = writeln!(text, "{row},town {},{}.5", row % 7, row * 3);
    }
    text
}

fn split(text: &str, dir: &Path, rows_per_sheet: Option<u32>) -> Result<ConvertReport, IqlebError> {
    let input = dir.join("in.csv");
    std::fs::write(&input, text).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        split: rows_per_sheet.map(|rows| TableSplit::Rows(NonZeroU32::new(rows).unwrap())),
        ..Default::default()
    };
    convert(&input, &dir.join("out.xlsx"), &options, |_| {})
}

fn sheets(dir: &Path) -> Vec<(String, Vec<Vec<Data>>)> {
    let mut book: Xlsx<_> = open_workbook(dir.join("out.xlsx")).unwrap();
    book.worksheets()
        .into_iter()
        .map(|(name, range)| (name, range.rows().map(<[Data]>::to_vec).collect()))
        .collect()
}

fn expected_row(row: usize) -> Vec<Data> {
    vec![
        Data::Float(row as f64),
        Data::String(format!("town {}", row % 7)),
        Data::Float(row as f64 * 3.0 + 0.5),
    ]
}

#[test]
fn a_chosen_row_count_sets_every_boundary() {
    for (rows, sizes) in [
        (0, vec![0]),
        (9, vec![9]),
        (10, vec![10]),
        (11, vec![10, 1]),
        (25, vec![10, 10, 5]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let report = split(&table(rows), dir.path(), Some(10)).unwrap();
        assert_eq!(report.rows, rows as u64);
        let sheets = sheets(dir.path());
        let names: Vec<_> = sheets.iter().map(|(name, _)| name.clone()).collect();
        let expected: Vec<_> = (1..=sizes.len()).map(|n| format!("Sheet{n}")).collect();
        assert_eq!(names, expected, "{rows} rows");
        let mut next = 0;
        for ((name, cells), size) in sheets.iter().zip(&sizes) {
            assert_eq!(cells[0], HEADER.map(|h| Data::String(h.into())), "{name}");
            assert_eq!(cells.len() - 1, *size, "{name}");
            for cells in &cells[1..] {
                assert_eq!(*cells, expected_row(next));
                next += 1;
            }
        }
        assert_eq!(next, rows);
    }
}

#[test]
fn a_table_that_fits_is_byte_identical() {
    let plain = tempfile::tempdir().unwrap();
    let fits = tempfile::tempdir().unwrap();
    split(&table(500), plain.path(), None).unwrap();
    split(&table(500), fits.path(), Some(500)).unwrap();
    assert_eq!(
        std::fs::read(plain.path().join("out.xlsx")).unwrap(),
        std::fs::read(fits.path().join("out.xlsx")).unwrap()
    );
}

#[test]
fn one_sheet_past_the_ceiling_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    split(&table(200), dir.path(), Some(1)).unwrap();
    assert_eq!(sheets(dir.path()).len(), 200);
    let before = std::fs::read(dir.path().join("out.xlsx")).unwrap();

    let error = split(&table(201), dir.path(), Some(1)).unwrap_err();

    assert_eq!(error.kind(), "write-failed");
    assert!(error
        .fields()
        .contains(&("detailTag", "split-too-many-sheets".to_string())));
    assert_eq!(std::fs::read(dir.path().join("out.xlsx")).unwrap(), before);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn every_sheet_has_the_same_widths() {
    let dir = tempfile::tempdir().unwrap();
    let text = format!("name\n{}\nb\nc\n", "wide ".repeat(8));
    split(&text, dir.path(), Some(1)).unwrap();
    let columns: Vec<String> = (1..=3)
        .map(|sheet| {
            let xml = part(dir.path(), &format!("xl/worksheets/sheet{sheet}.xml"));
            let from = xml.find("<cols>").unwrap();
            xml[from..xml.find("</cols>").unwrap()].to_string()
        })
        .collect();
    assert_eq!(columns[0], columns[1]);
    assert_eq!(columns[1], columns[2]);
}

fn part(dir: &Path, name: &str) -> String {
    let file = std::fs::File::open(dir.join("out.xlsx")).unwrap();
    let mut book = zip::ZipArchive::new(file).unwrap();
    std::io::read_to_string(book.by_name(name).unwrap()).unwrap()
}

#[test]
fn a_long_cell_names_its_source_row() {
    let dir = tempfile::tempdir().unwrap();
    let text = format!("name\na\nb\nc\n{}\n", "x".repeat(32_768));
    let error = split(&text, dir.path(), Some(2)).unwrap_err();
    match error {
        IqlebError::ExcelCellLength { row, .. } => assert_eq!(row, 4),
        other => panic!("expected ExcelCellLength, got {other}"),
    }
    assert!(!dir.path().join("out.xlsx").exists());
}

#[test]
fn notes_count_the_cells_of_every_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let text = "n\n9007199254740993\n9007199254740995\n9007199254740997\n";
    let report = split(text, dir.path(), Some(1)).unwrap();
    assert_eq!(report.note_details.len(), 1);
    assert_eq!(report.note_details[0].count, Some(3));
}

#[test]
#[ignore = "writes more than a million rows; run by hand"]
fn a_full_sheet_continues_on_the_next() {
    for (rows, sizes) in [
        (1_048_575, vec![1_048_575]),
        (1_048_576, vec![1_048_575, 1]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        split(&table(rows), dir.path(), Some(u32::MAX)).unwrap();
        let written: Vec<_> = sheets(dir.path())
            .iter()
            .map(|(_, cells)| cells.len() - 1)
            .collect();
        assert_eq!(written, sizes);
    }
}
