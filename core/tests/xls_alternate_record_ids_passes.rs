use super::xls_alternate_record_ids::{formula_at, rows_of};
use super::xls_formula_string_continue::{bof, container, label, record};
use crate::common::csv_text::csv_text;

fn text_formula(kind: u16, row: u16, length: usize) -> Vec<u8> {
    let first = length.min(8221);
    let mut head = (length as u16).to_le_bytes().to_vec();
    head.push(0);
    head.extend(vec![b'x'; first]);
    let mut out = formula_at(kind, row, 0, f64::from_bits(0xFFFF_0000_0000_0000), 0, &[]);
    out.extend(record(0x0207, &head));
    let mut rest = vec![0];
    rest.extend(vec![b'x'; length - first]);
    out.extend(record(0x003C, &rest));
    out
}

fn xf(format: u16) -> Vec<u8> {
    let mut data = vec![0, 0];
    data.extend(format.to_le_bytes());
    data.extend([0; 16]);
    record(0x00E0, &data)
}

fn book(globals: Vec<u8>, cells: Vec<u8>) -> Vec<u8> {
    book_from(bof(5), globals, cells)
}

fn book_from(first: Vec<u8>, globals: Vec<u8>, cells: Vec<u8>) -> Vec<u8> {
    let bound = |offset: u32| {
        let mut data = offset.to_le_bytes().to_vec();
        data.extend([0, 0, 1, 0, b'S']);
        record(0x0085, &data)
    };
    let mut stream = [first, globals].concat();
    let offset = stream.len() + bound(0).len() + 4;
    stream.extend(bound(offset as u32));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(0x10));
    stream.extend(label(0, 0, "d"));
    stream.extend(cells);
    stream.extend(record(0x000A, &[]));
    stream.resize(stream.len().max(4096), 0);
    stream
}

fn converted(stream: &[u8]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xls");
    std::fs::write(&path, container(stream)).unwrap();
    rows_of(&path)
}

#[test]
fn an_alternate_id_formula_keeps_a_long_string_result_in_full() {
    for kind in [0x0006, 0x0206, 0x0406] {
        let rows = converted(&book(Vec::new(), text_formula(kind, 1, 9000)));
        assert_eq!(rows, ["x".repeat(9000)], "{kind:#06x}");
    }
}

#[test]
fn an_alternate_id_formula_with_a_zero_date_in_a_1904_workbook_is_the_epoch_day() {
    let globals = [record(0x0022, &1u16.to_le_bytes()), xf(0), xf(14)].concat();
    for kind in [0x0006, 0x0206, 0x0406] {
        let cells = [(1, 0.0), (2, 1.0)]
            .into_iter()
            .flat_map(|(row, serial)| formula_at(kind, row, 1, serial, 0, &[]))
            .collect();
        let rows = converted(&book(globals.clone(), cells));
        assert_eq!(rows, ["1904-01-01", "1904-01-02"], "{kind:#06x}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_alternate_id_formula_at_the_far_corner_of_a_sheet_is_refused() {
    use super::excel_legacy_allocation as allocation;
    let dir = tempfile::tempdir().unwrap();
    let mut far_formula = formula_at(0x0406, 65535, 0, 1.0, 0, &[]);
    far_formula[6..8].copy_from_slice(&65535u16.to_le_bytes());
    let stream = allocation::workbook_stream(&[
        allocation::dimensions(1, 1),
        allocation::number(0, 0),
        far_formula,
    ]);
    let path = allocation::write(
        dir.path(),
        "corner.xls",
        &allocation::container(&stream).bytes(),
    );
    allocation::assert_refused_within_cap(&path);
}

#[test]
fn an_alternate_id_formula_with_a_wide_string_literal_keeps_its_cached_text() {
    let units: Vec<u16> = "😀😀".encode_utf16().collect();
    let mut literal = vec![0x17, units.len() as u8, 1];
    let mut result = (units.len() as u16).to_le_bytes().to_vec();
    result.push(1);
    for unit in units {
        literal.extend(unit.to_le_bytes());
        result.extend(unit.to_le_bytes());
    }
    for kind in [0x0006, 0x0206, 0x0406] {
        let mut cells = formula_at(
            kind,
            1,
            0,
            f64::from_bits(0xFFFF_0000_0000_0000),
            literal.len() as u16,
            &literal,
        );
        cells.extend(record(0x0207, &result));
        assert_eq!(converted(&book(Vec::new(), cells)), ["😀😀"], "{kind:#06x}");
    }
}

fn gap_formula() -> Vec<u8> {
    formula_at(0x0406, 1, 0, 2.5, 0, &[])
}

#[test]
fn a_two_byte_bof_record_still_opens_the_workbook_for_the_alternate_id_pass() {
    let first = record(0x0809, &[0x00, 0x06]);
    assert_eq!(
        converted(&book_from(first, Vec::new(), gap_formula())),
        ["2.5"]
    );
}

#[test]
fn a_stream_that_does_not_open_with_a_bof_record_is_not_rewritten() {
    let first = [record(0x00FF, &[0x00, 0x06]), bof(5)].concat();
    let cells = [
        formula_at(0x0006, 1, 0, 2.5, 0, &[]),
        record(0x0200, &[0; 18]),
    ]
    .concat();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xls");
    std::fs::write(&path, container(&book_from(first, Vec::new(), cells))).unwrap();
    let error = csv_text(&path).unwrap_err().to_string();
    assert!(
        error.contains("the Excel reader could not decode this file"),
        "{error}"
    );
}

#[test]
fn a_formula_record_running_past_the_end_of_the_stream_is_left_to_calamine() {
    let mut stream = book(Vec::new(), gap_formula());
    stream.extend([0x06, 0x04, 0xFF, 0xFF]);
    assert_eq!(converted(&stream), ["2.5"]);
}

#[test]
fn record_ids_that_only_resemble_a_formula_id_are_not_formulas() {
    let cells = [0x0106, 0x0306, 0x0806]
        .into_iter()
        .flat_map(|kind| record(kind, &[1, 2, 3, 4, 5]))
        .chain(gap_formula())
        .collect();
    assert_eq!(converted(&book(Vec::new(), cells)), ["2.5"]);
}
