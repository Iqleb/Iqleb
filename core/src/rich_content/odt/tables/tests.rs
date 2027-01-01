use std::io::Write;

use super::super::read_odt_with_control;
use super::CELLS_BUILT;
use crate::document_security::WorkControl;
use crate::rich_content::table_copies::{COPIED, MAX_COPIED_TABLE_BYTES};

fn table(rows: usize, repeated: usize, text: usize) -> String {
    let cell = format!(
        "<table:table-cell table:number-columns-repeated=\"{repeated}\"><text:p>{}</text:p></table:table-cell>",
        "r".repeat(text)
    );
    let row = format!(
        "<table:table-row table:number-rows-repeated=\"{repeated}\">{cell}</table:table-row>"
    );
    format!("<table:table>{}</table:table>", row.repeat(rows))
}

fn charged(body: &str) -> (Option<&'static str>, u64) {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("document.odt");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).expect("create"));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("mimetype", stored).expect("mimetype");
    write!(writer, "application/vnd.oasis.opendocument.text").expect("write");
    writer.start_file("content.xml", stored).expect("content");
    write!(
        writer,
        "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" office:version=\"1.3\"><office:body><office:text>{body}</office:text></office:body></office:document-content>"
    )
    .expect("write");
    writer.finish().expect("finish");
    COPIED.with(|copied| copied.set(0));
    let refused = read_odt_with_control(&path, &WorkControl::default())
        .err()
        .map(|error| error.kind());
    (refused, COPIED.with(std::cell::Cell::get))
}

#[test]
fn a_document_without_repeats_charges_nothing() {
    assert_eq!(charged(&table(20, 1, 40)), (None, 0));
}

#[test]
fn accepted_tables_charge_in_step_with_the_file() {
    let (refused, small) = charged(&table(5, 8, 100));
    assert_eq!(refused, None);
    let (refused, large) = charged(&table(40, 8, 100));
    assert_eq!(refused, None);
    assert!(small > 0);
    assert_eq!(large, 8 * small);
}

fn assert_stops(small: &str, large: &str, cells: usize) {
    for body in [small, large] {
        CELLS_BUILT.with(|built| built.set(0));
        let (refused, bytes) = charged(body);
        assert_eq!(refused, Some("limit-exceeded"));
        assert!(bytes <= MAX_COPIED_TABLE_BYTES);
        let built = CELLS_BUILT.with(std::cell::Cell::get);
        assert!(built <= cells, "{built}");
    }
}

#[test]
fn many_short_cells_stop_at_the_model_limit() {
    assert_stops(&table(6, 256, 1), &table(48, 256, 1), 250_000);
}

#[test]
fn a_long_text_stops_at_the_byte_limit() {
    assert_stops(&table(1, 256, 8 << 10), &table(1, 256, 64 << 10), 256);
    assert_stops(&table(1, 256, 2 << 20), &table(1, 256, 8 << 20), 0);
}

fn cells(count: usize, repeated: usize) -> String {
    format!("<table:table-cell table:number-columns-repeated=\"{repeated}\"/>").repeat(count)
}

#[test]
fn rows_are_checked_before_they_are_filled_to_one_width() {
    let ragged = |wide: usize| {
        let short = format!(
            "<table:table-row table:number-rows-repeated=\"256\">{}</table:table-row>",
            cells(1, 1)
        );
        format!(
            "<table:table>{short}<table:table-row>{}</table:table-row></table:table>",
            cells(wide, 1)
        )
    };
    assert_stops(&ragged(1_000), &ragged(8_000), 256 + 8_000);
}

#[test]
fn cells_outside_a_row_stop_at_the_model_limit() {
    let stray = |count| format!("<table:table>{}</table:table>", cells(count, 256));
    assert_stops(&stray(1_000), &stray(8_000), 250_000);
}
