pub(super) use crate::common::xls_book::{container, record};
pub(super) use crate::excel_legacy_container::bof;
use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};
use std::path::{Path, PathBuf};

pub(super) fn label(row: u16, column: u16, text: &str) -> Vec<u8> {
    let mut body = row.to_le_bytes().to_vec();
    body.extend(column.to_le_bytes());
    body.extend([0, 0]);
    body.extend((text.len() as u16).to_le_bytes());
    body.push(0);
    body.extend(text.as_bytes());
    record(0x0204, &body)
}

fn formula(row: u16, column: u16) -> Vec<u8> {
    let mut body = row.to_le_bytes().to_vec();
    body.extend(column.to_le_bytes());
    body.extend([0, 0]);
    body.extend([0x00, 0, 0, 0, 0, 0, 0xFF, 0xFF]);
    body.extend([0; 6]);
    body.extend([0, 0]);
    record(0x0006, &body)
}

fn segment(units: &[u16], from: usize, room: usize) -> (Vec<u8>, usize) {
    let latin = units[from] < 0x100;
    let width = if latin { 1 } else { 2 };
    let mut taken = 0;
    while from + taken < units.len()
        && taken < room / width
        && (!latin || units[from + taken] < 0x100)
    {
        taken += 1;
    }
    let mut bytes = vec![u8::from(!latin)];
    for unit in &units[from..from + taken] {
        if latin {
            bytes.push(*unit as u8);
        } else {
            bytes.extend(unit.to_le_bytes());
        }
    }
    (bytes, taken)
}

pub(super) fn formula_text(row: u16, column: u16, text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = formula(row, column);
    let (first, mut done) = if units.is_empty() {
        (vec![0], 0)
    } else {
        segment(&units, 0, 8221)
    };
    let mut body = (units.len() as u16).to_le_bytes().to_vec();
    body.extend(first);
    out.extend(record(0x0207, &body));
    while done < units.len() {
        let (bytes, taken) = segment(&units, done, 8223);
        out.extend(record(0x003C, &bytes));
        done += taken;
    }
    out
}

pub(super) struct Sheet {
    pub(super) name: &'static str,
    pub(super) visibility: u8,
    pub(super) cells: Vec<Vec<u8>>,
}

fn data_sheet(name: &'static str, visibility: u8, texts: &[&str]) -> Sheet {
    let mut cells = vec![label(0, 0, "f"), label(0, 1, "tag")];
    for (index, text) in texts.iter().enumerate() {
        let row = index as u16 + 1;
        cells.push(formula_text(row, 0, text));
        cells.push(label(row, 1, &format!("tag{index}")));
    }
    Sheet {
        name,
        visibility,
        cells,
    }
}

fn workbook(sheets: &[Sheet]) -> Vec<u8> {
    let bound = |position: usize, sheet: &Sheet| {
        let mut body = (position as u32).to_le_bytes().to_vec();
        body.extend([sheet.visibility, 0, sheet.name.len() as u8, 0]);
        body.extend(sheet.name.as_bytes());
        record(0x0085, &body)
    };
    let globals = bof(5).len()
        + sheets
            .iter()
            .map(|sheet| bound(0, sheet).len())
            .sum::<usize>()
        + record(0x000A, &[]).len();
    let mut substreams = Vec::new();
    let mut positions = Vec::new();
    for sheet in sheets {
        positions.push(globals + substreams.len());
        substreams.extend(bof(0x10));
        let mut dimensions = 0u32.to_le_bytes().to_vec();
        dimensions.extend(60u32.to_le_bytes());
        dimensions.extend([0, 0, 2, 0, 0, 0]);
        substreams.extend(record(0x0200, &dimensions));
        for cell in &sheet.cells {
            substreams.extend(cell);
        }
        substreams.extend(record(0x000A, &[]));
    }
    let mut stream = bof(5);
    for (sheet, position) in sheets.iter().zip(&positions) {
        stream.extend(bound(*position, sheet));
    }
    stream.extend(record(0x000A, &[]));
    stream.extend(substreams);
    stream.resize(stream.len().max(4096), 0);
    stream
}

pub(super) fn write_workbook(dir: &Path, sheets: &[Sheet]) -> PathBuf {
    let path = dir.join("book.xls");
    std::fs::write(&path, container(&workbook(sheets))).unwrap();
    path
}

pub(super) fn read(path: &Path, sheet: SheetSelector) -> Vec<(String, String)> {
    let output = path.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(sheet),
        ..Default::default()
    };
    convert(path, &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(&output)
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| {
            let (text, tag) = line.rsplit_once(',').unwrap();
            (text.trim_matches('"').to_string(), tag.to_string())
        })
        .collect()
}

fn lengths(rows: &[(String, String)]) -> Vec<usize> {
    rows.iter().map(|(text, _)| text.chars().count()).collect()
}

#[test]
fn a_latin_1_formula_string_is_read_in_full_across_the_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let texts: Vec<String> = [8000, 8221, 8222, 16000, 32767]
        .iter()
        .map(|n| "x".repeat(*n))
        .collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let path = write_workbook(dir.path(), &[data_sheet("Data", 0, &refs)]);
    let rows = read(&path, SheetSelector::Index(0));
    assert_eq!(lengths(&rows), [8000, 8221, 8222, 16000, 32767]);
    for ((text, tag), index) in rows.iter().zip(0..) {
        assert_eq!(*tag, format!("tag{index}"));
        assert!(text.chars().all(|c| c == 'x'));
    }
}

#[test]
fn a_utf_16_formula_string_is_read_in_full_across_the_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let texts: Vec<String> = [4000, 4110, 4111, 32767]
        .iter()
        .map(|n| "中".repeat(*n))
        .collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let path = write_workbook(dir.path(), &[data_sheet("Data", 0, &refs)]);
    let rows = read(&path, SheetSelector::Index(0));
    assert_eq!(lengths(&rows), [4000, 4110, 4111, 32767]);
    assert!(rows.iter().all(|(text, _)| text.chars().all(|c| c == '中')));
}

#[test]
fn a_continuation_that_switches_the_flag_byte_keeps_both_halves() {
    let dir = tempfile::tempdir().unwrap();
    let mixed = format!(
        "{}{}{}",
        "a".repeat(9000),
        "中".repeat(5000),
        "z".repeat(9000)
    );
    let split_pair = format!("{}😀tail", "中".repeat(4109));
    let path = write_workbook(dir.path(), &[data_sheet("Data", 0, &[&mixed, &split_pair])]);
    let rows = read(&path, SheetSelector::Index(0));
    assert_eq!(rows[0].0, mixed);
    assert_eq!(rows[1].0, split_pair);
}

#[test]
fn short_formula_strings_and_plain_cells_beside_long_ones_are_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let long = "q".repeat(20000);
    let path = write_workbook(dir.path(), &[data_sheet("Data", 0, &["short", &long, ""])]);
    let rows = read(&path, SheetSelector::Index(0));
    assert_eq!(rows[0], ("short".to_string(), "tag0".to_string()));
    assert_eq!(rows[1], (long, "tag1".to_string()));
    assert_eq!(rows[2].1, "tag2");
}

#[test]
fn long_formula_strings_follow_their_own_sheet_after_a_hidden_one() {
    let dir = tempfile::tempdir().unwrap();
    let hidden = "h".repeat(12000);
    let visible = "v".repeat(15000);
    let path = write_workbook(
        dir.path(),
        &[
            data_sheet("Hidden", 1, &[&hidden]),
            data_sheet("Data", 0, &[&visible]),
        ],
    );
    let first = read(&path, SheetSelector::Name("Hidden".to_string()));
    let second = read(&path, SheetSelector::Name("Data".to_string()));
    assert_eq!(first[0].0, hidden);
    assert_eq!(second[0].0, visible);
}
