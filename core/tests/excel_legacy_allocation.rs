#![cfg(target_os = "linux")]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

pub(crate) use crate::excel_legacy_container::*;

const CHILD_PATH: &str = "IQLEB_LEGACY_ALLOCATION_CHILD";
const CHILD_TEST: &str = "excel_legacy_allocation::refusal_child";
const ADDRESS_SPACE_KIB: u64 = 3 * 1024 * 1024;
const FIXTURE_XLSB: &str = "tests/fixtures/chart-sheets/charted.xlsb";

pub(crate) fn xlsb_with_sheet(dir: &Path, name: &str, cells: &[(u32, u32)]) -> PathBuf {
    let header = |kind: u16, length: usize| {
        let mut out = vec![(kind & 0x7F) as u8 | 0x80, (kind >> 7) as u8];
        out.push(length as u8);
        out
    };
    let mut sheet = header(0x81, 0);
    sheet.extend(header(0x94, 16));
    sheet.extend([0u8; 16]);
    sheet.extend(header(0x91, 0));
    for (row, column) in cells {
        sheet.extend([0x00, 4]);
        sheet.extend(row.to_le_bytes());
        sheet.push(0x05);
        sheet.push(16);
        sheet.extend(column.to_le_bytes());
        sheet.extend(0u32.to_le_bytes());
        sheet.extend(1.5f64.to_le_bytes());
    }
    sheet.extend(header(0x92, 0));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_XLSB);
    let mut source = zip::ZipArchive::new(std::fs::File::open(fixture).unwrap()).unwrap();
    let path = dir.join(name);
    let mut target = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for index in 0..source.len() {
        let mut item = source.by_index(index).unwrap();
        let name = item.name().unwrap().to_string();
        target.start_file(name.clone(), options).unwrap();
        if name == "xl/worksheets/sheet1.bin" {
            target.write_all(&sheet).unwrap();
        } else {
            std::io::copy(&mut item, &mut target).unwrap();
        }
    }
    target.finish().unwrap();
    path
}

fn run_child(path: &Path) -> std::process::Output {
    Command::new("sh")
        .arg("-c")
        .arg(format!(
            "ulimit -v {ADDRESS_SPACE_KIB}; exec \"$0\" --exact {CHILD_TEST} --nocapture"
        ))
        .arg(std::env::current_exe().unwrap())
        .env(CHILD_PATH, path)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap()
}

pub(crate) fn assert_refused_within_cap(path: &Path) {
    let output = run_child(path);
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success(),
        "{} must be refused cleanly under a {} KiB address-space cap, got {:?}:\n{log}",
        path.display(),
        ADDRESS_SPACE_KIB,
        output.status
    );
}

#[test]
fn refusal_child() {
    let Ok(path) = std::env::var(CHILD_PATH) else {
        return;
    };
    let path = PathBuf::from(path);
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let output = path.with_extension("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let converted = convert(&path, &output, &options, |_| {})
        .unwrap_err()
        .to_string();
    let inspected = inspect(&path, None).unwrap_err().to_string();
    for message in [converted, inspected] {
        assert!(message.contains(&name), "{message}");
    }
}

#[test]
fn the_generated_workbook_converts_when_it_is_valid() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "valid.xls", &valid_workbook().bytes());
    let output = dir.path().join("valid.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let report = convert(&path, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 1);
}

#[test]
fn a_declared_dimension_beyond_any_memory_budget_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let stream = workbook_stream(&[dimensions(u32::MAX, u16::MAX), number(0, 0)]);
    let path = write(dir.path(), "dimension.xls", &container(&stream).bytes());
    assert_refused_within_cap(&path);
}

#[test]
fn one_cell_at_the_far_corner_of_a_sheet_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let stream = workbook_stream(&[dimensions(1, 1), number(0, 0), number(65535, 65535)]);
    let path = write(dir.path(), "corner.xls", &container(&stream).bytes());
    assert_refused_within_cap(&path);
}

#[test]
fn a_far_cell_after_a_nested_substream_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let stream = workbook_stream(&[
        bof(0x0020),
        record(0x000A, &[]),
        dimensions(1, 1),
        number(0, 0),
        number(65535, 65535),
    ]);
    let path = write(dir.path(), "nested.xls", &container(&stream).bytes());
    assert_refused_within_cap(&path);
}

fn nested_substream(inner: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut records = vec![bof(0x0020)];
    records.extend(inner.iter().cloned());
    records.push(record(0x000A, &[]));
    records
}

fn convert_rows(dir: &Path, name: &str, sheet_records: &[Vec<u8>]) -> u64 {
    let path = write(
        dir,
        name,
        &container(&workbook_stream(sheet_records)).bytes(),
    );
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&path, &dir.join("out.csv"), &options, |_| {})
        .unwrap()
        .rows as u64
}

#[test]
fn a_far_cell_after_doubly_nested_substreams_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let stream = workbook_stream(
        &nested_substream(&nested_substream(&[number(0, 0)]))
            .into_iter()
            .chain([dimensions(1, 1), number(0, 0), number(65535, 65535)])
            .collect::<Vec<_>>(),
    );
    let path = write(dir.path(), "doubly.xls", &container(&stream).bytes());
    assert_refused_within_cap(&path);
}

#[test]
fn a_far_cell_inside_a_nested_substream_is_not_charged() {
    let dir = tempfile::tempdir().unwrap();
    let mut sheet = vec![dimensions(2, 1), number(0, 0)];
    sheet.extend(nested_substream(&[number(65535, 65535)]));
    sheet.push(number(1, 0));
    assert_eq!(convert_rows(dir.path(), "inside.xls", &sheet), 1);
}

#[test]
fn a_far_cell_after_the_sheet_end_is_not_charged() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = vec![
        dimensions(1, 1),
        number(0, 0),
        record(0x000A, &[]),
        number(65535, 65535),
    ];
    assert_eq!(convert_rows(dir.path(), "after_end.xls", &sheet), 0);
}

#[test]
fn a_far_cell_after_an_unclosed_nested_substream_is_not_charged() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = vec![
        dimensions(1, 1),
        number(0, 0),
        bof(0x0020),
        number(65535, 65535),
    ];
    let path = write(
        dir.path(),
        "unclosed.xls",
        &container(&workbook_stream(&sheet)).bytes(),
    );
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let message = convert(&path, &dir.path().join("out.csv"), &options, |_| {})
        .unwrap_err()
        .to_string();
    assert!(!message.contains("memory"), "{message}");
}

#[test]
fn cells_after_a_nested_substream_within_the_box_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let mut sheet = nested_substream(&[]);
    sheet.extend([dimensions(3, 1), number(0, 0), number(2, 0)]);
    assert_eq!(convert_rows(dir.path(), "after.xls", &sheet), 2);
}

#[test]
fn many_sheets_that_each_fit_but_do_not_fit_together_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..64).map(|index| format!("S{index}")).collect();
    let stream = workbook_with_sheets(&names, &[number(0, 0), number(65535, 255)]);
    let path = write(dir.path(), "sheets.xls", &container(&stream).bytes());
    assert_refused_within_cap(&path);
}

#[test]
fn a_header_that_declares_more_fat_sectors_than_the_file_holds_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (name, at, value) in [
        ("fat.xls", 44, 0x7FFF_FFFF),
        ("minifat.xls", 64, 0x00FF_FFFF),
        ("difat.xls", 72, 0x7FFF_FFFF),
    ] {
        let mut file = valid_workbook();
        set_u32(&mut file.header, at, value);
        let path = write(dir.path(), name, &file.bytes());
        assert_refused_within_cap(&path);
    }
}

#[test]
fn a_difat_chain_that_loops_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = valid_workbook();
    set_u32(&mut file.header, 68, 0);
    file.fat[0] = 0;
    let mut bytes = file.bytes();
    let difat_next = SECTOR + SECTOR - 4;
    bytes[difat_next..difat_next + 4].copy_from_slice(&0u32.to_le_bytes());
    let path = write(dir.path(), "difat_loop.xls", &bytes);
    assert_refused_within_cap(&path);
}

#[test]
fn a_directory_chain_that_loops_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = valid_workbook();
    file.fat[1] = 1;
    let path = write(dir.path(), "directory_loop.xls", &file.bytes());
    assert_refused_within_cap(&path);
}

#[test]
fn a_looping_stream_larger_than_the_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = valid_workbook();
    file.fat[2] = 2;
    set_u32(&mut file.directory, 128 + 120, u32::MAX);
    let path = write(dir.path(), "stream_size.xls", &file.bytes());
    assert_refused_within_cap(&path);
}

#[test]
fn an_xlsb_cell_at_the_far_corner_of_a_sheet_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = xlsb_with_sheet(dir.path(), "corner.xlsb", &[(0, 0), (1_048_575, 16_382)]);
    assert_refused_within_cap(&path);
}

#[test]
fn an_xlsb_cell_beyond_the_last_excel_column_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = xlsb_with_sheet(dir.path(), "wide.xlsb", &[(0, 0), (1, 8_650_752)]);
    assert_refused_within_cap(&path);
}

#[test]
fn an_xlsb_sheet_of_ordinary_extent_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = xlsb_with_sheet(dir.path(), "small.xlsb", &[(0, 0), (3, 2)]);
    let output = dir.path().join("small.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let report = convert(&path, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 3);
}
