use super::support::*;
use crate::common::csv_text::sheet_csv;
use crate::xls_formula_string_continue::{label, write_workbook, Sheet};
use crate::xls_label_byte_order_marks::wide_label;
use crate::xls_short_records::{bof, boundsheet, BIFF5};
use iqleb_core::SheetSelector;
use std::path::Path;

const BOM: char = '\u{feff}';

fn csv_of(book: &Path, sheet: SheetSelector) -> String {
    sheet_csv(book, Some(sheet)).unwrap()
}

fn named(name: &'static str, cells: Vec<Vec<u8>>) -> Sheet {
    Sheet {
        name,
        visibility: 0,
        cells,
    }
}

#[test]
fn sheets_sharing_a_name_restore_the_text_of_the_last_one() {
    let dir = tempfile::tempdir().unwrap();
    let marked = format!("{BOM}last");
    let read = |sheets: [Sheet; 2]| {
        let book = write_workbook(dir.path(), &sheets);
        csv_of(&book, SheetSelector::Name("D".into()))
    };
    let plain = || named("D", vec![label(0, 0, "h"), wide_label(1, 0, "first")]);
    let stamped = || named("D", vec![label(0, 0, "h"), wide_label(1, 0, &marked)]);
    assert_eq!(read([plain(), stamped()]), format!("h\n{marked}\n"));
    assert_eq!(read([stamped(), plain()]), "h\nfirst\n");
}

fn biff5_stream(cells: &[Vec<u8>]) -> Vec<u8> {
    let mut globals = bof(BIFF5, 5);
    let length = globals.len() + boundsheet(BIFF5, 0).len() + 4;
    globals.extend(boundsheet(BIFF5, length));
    globals.extend(record(0x000A, &[]));
    globals.extend(bof(BIFF5, 0x10));
    let mut dimensions = 0u16.to_le_bytes().to_vec();
    dimensions.extend((cells.len() as u16).to_le_bytes());
    dimensions.extend([0, 0, 1, 0, 0, 0]);
    globals.extend(record(0x0200, &dimensions));
    globals.extend(cells.concat());
    globals.extend(record(0x000A, &[]));
    globals
}

fn biff5_label(row: u16, text: &[u8], padding: &[u8]) -> Vec<u8> {
    let mut data = row.to_le_bytes().to_vec();
    data.extend([0, 0, 0, 0]);
    data.extend((text.len() as u16).to_le_bytes());
    data.extend(text);
    data.extend(padding);
    record(0x0204, &data)
}

fn read_biff5(container: Container, stream: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xls");
    std::fs::write(&book, container(stream)).unwrap();
    csv_of(&book, SheetSelector::Index(0))
}

#[test]
fn an_excel_5_label_that_looks_like_a_marked_string_is_read_as_stored() {
    for container in CONTAINERS {
        let cells = [
            biff5_label(0, b"h", &[]),
            biff5_label(1, &[0x01], &[0xFF, 0xFE, 0x61, 0x00]),
            biff5_label(2, &[0x01], &[0xFE, 0xFF, 0x62, 0x00]),
        ];
        assert_eq!(
            read_biff5(container, &biff5_stream(&cells)),
            "h\n\u{1}\n\u{1}\n"
        );
    }
}

#[test]
fn a_custom_date_format_reads_a_zero_serial_as_the_epoch_date_in_a_1904_workbook() {
    for container in CONTAINERS {
        let book = FormatBook {
            formats: vec![format_record(164, "\"Day: \"dd")],
            xfs: vec![xf_record(0), xf_record(164)],
            cells: &[(0.0, 1), (1.0, 1)],
            date1904: true,
        };
        assert_eq!(
            convert_format_book(container, &book).unwrap(),
            ["1904-01-01", "1904-01-02"]
        );
    }
}

fn biff5_date_stream() -> Vec<u8> {
    let zero = || {
        let mut data = vec![0, 0, 0, 0, 1, 0];
        data.extend(0f64.to_le_bytes());
        record(0x0203, &data)
    };
    let mut globals = bof(BIFF5, 5);
    globals.extend(record(0x0022, &1u16.to_le_bytes()));
    globals.extend(xf_record(0));
    globals.extend(xf_record(14));
    globals.extend(zero());
    let length = globals.len() + boundsheet(BIFF5, 0).len() + 4;
    globals.extend(boundsheet(BIFF5, length));
    globals.extend(record(0x000A, &[]));
    globals.extend(bof(BIFF5, 0x10));
    globals.extend(record(0x0200, &[0, 0, 1, 0, 0, 0, 1, 0, 0, 0]));
    globals.extend(zero());
    globals.extend(record(0x000A, &[]));
    globals
}

#[test]
fn an_excel_5_zero_serial_with_a_zero_record_in_the_globals_is_not_restored() {
    for container in CONTAINERS {
        assert_eq!(read_biff5(container, &biff5_date_stream()), "1899-12-31\n");
    }
}
