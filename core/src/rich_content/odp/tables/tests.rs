use super::super::read_odp_with_control;
use crate::document_security::WorkControl;
use crate::rich_content::table_copies::{COPIED, MAX_COPIED_TABLE_BYTES};

fn table(rows: usize, columns: usize, text: usize) -> String {
    format!(
        "<table:table><table:table-row table:number-rows-repeated=\"{rows}\"><table:table-cell table:number-columns-repeated=\"{columns}\"><text:p>{}</text:p></table:table-cell></table:table-row></table:table>",
        "r".repeat(text)
    )
}

fn short_rows() -> String {
    format!(
        "<table:table><table:table-column table:number-columns-repeated=\"256\"/>{}</table:table>",
        "<table:table-row/>".repeat(4_096)
    )
}

fn charged(table: &str, count: usize) -> (Option<&'static str>, u64) {
    let frames = format!("<draw:frame svg:width=\"6cm\" svg:height=\"2cm\">{table}</draw:frame>")
        .repeat(count);
    let deck = format!(
        "<office:document xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" office:mimetype=\"application/vnd.oasis.opendocument.presentation\" office:version=\"1.3\"><office:body><office:presentation><draw:page draw:name=\"A\">{frames}</draw:page></office:presentation></office:body></office:document>"
    );
    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("deck.fodp");
    std::fs::write(&path, deck).expect("write");
    COPIED.with(|copied| copied.set(0));
    let refused = read_odp_with_control(&path, &WorkControl::default())
        .err()
        .map(|error| error.kind());
    (refused, COPIED.with(std::cell::Cell::get))
}

#[test]
fn a_deck_without_repeats_charges_nothing() {
    assert_eq!(charged(&table(1, 1, 40), 20), (None, 0));
}

#[test]
fn accepted_tables_charge_in_step_with_the_file() {
    let (refused, small) = charged(&table(8, 8, 100), 5);
    assert_eq!(refused, None);
    let (refused, large) = charged(&table(8, 8, 100), 40);
    assert_eq!(refused, None);
    assert!(small > 0);
    assert_eq!(large, 8 * small);
}

fn assert_stops(table: &str, count: usize) {
    let (refused, small) = charged(table, count);
    assert_eq!(refused, Some("limit-exceeded"));
    let (refused, large) = charged(table, 8 * count);
    assert_eq!(refused, Some("limit-exceeded"));
    assert_eq!(small, large);
    assert!(small <= MAX_COPIED_TABLE_BYTES);
}

#[test]
fn the_first_family_stops_at_the_byte_limit() {
    assert_stops(&table(256, 256, 8 << 10), 1);
}

#[test]
fn the_second_family_stops_at_the_byte_limit() {
    assert_stops(&table(390, 256, 1), 12);
}

#[test]
fn the_fourth_family_stops_at_the_byte_limit() {
    assert_stops(&table(1, 256, 8 << 10), 200);
}

#[test]
fn the_third_family_stops_at_the_byte_limit() {
    assert_stops(&short_rows(), 12);
}
