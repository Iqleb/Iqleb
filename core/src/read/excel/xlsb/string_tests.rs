use super::charge_tests::record;
use super::rewrite_cells;
use super::strings::{item_sizes, SharedItems, TextCharge};
use crate::read::dimensions::{text_cell_size, Extent, TextCell};
use std::io;

fn sheet_text(sheet: &[u8], lengths: &[(u64, u64)]) -> (u64, u64) {
    let items = SharedItems::new(lengths.to_vec());
    let mut charge = TextCharge::new(&items);
    let _ = rewrite_cells(
        &mut &sheet[..],
        &mut io::sink(),
        &mut Extent::default(),
        &mut charge,
        &[],
    );
    (charge.cells, charge.size)
}

fn table_size(items: &[(u64, u64)]) -> u64 {
    items
        .iter()
        .map(|&(units, bytes)| text_cell_size(TextCell::Table, units, bytes))
        .sum()
}

fn item(characters: u32, payload: &[u8]) -> Vec<u8> {
    let mut body = vec![0];
    body.extend(characters.to_le_bytes());
    body.extend(payload);
    record(0x13, &body)
}

fn units(text: &[u16]) -> Vec<u8> {
    text.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

fn ascii(count: usize) -> Vec<u8> {
    units(&vec![0x78; count])
}

fn cell(typ: u16, index: u32) -> Vec<u8> {
    let mut body = vec![0; if typ == 0x07 { 8 } else { 4 }];
    body.extend(index.to_le_bytes());
    record(typ, &body)
}

#[test]
fn each_string_item_is_measured_in_units_and_utf8_bytes() {
    let mut table = record(0x9F, &[0; 8]);
    table.extend(item(3, &ascii(3)));
    table.extend(item(5, &units(&[0x41, 0xE9, 0x4E2D, 0xD83D, 0xDE00])));
    table.extend(item(0, &[]));
    assert_eq!(
        item_sizes(table.as_slice()),
        [(3, 3), (5, 1 + 2 + 3 + 4), (0, 0)]
    );
}

#[test]
fn a_declared_length_cannot_exceed_the_record_that_holds_it() {
    let table = item(u32::MAX, &ascii(3));
    assert_eq!(item_sizes(table.as_slice()), [(3, 3)]);
}

#[test]
fn an_item_over_the_record_cap_keeps_every_later_index_aligned() {
    let characters = 600_000;
    let mut table = item(characters, &ascii(characters as usize));
    table.extend(item(1, &ascii(1)));
    let lengths = item_sizes(table.as_slice());
    assert_eq!(lengths.len(), 2);
    assert_eq!(
        lengths[0],
        (u64::from(characters), u64::from(characters) * 3)
    );
    assert_eq!(lengths[1], (1, 1));
}

#[test]
fn an_item_too_short_to_hold_a_length_counts_as_empty() {
    let mut table = record(0x13, &[0, 1]);
    table.extend(item(2, &ascii(2)));
    assert_eq!(item_sizes(table.as_slice()), [(0, 0), (2, 2)]);
}

#[test]
fn a_truncated_table_keeps_what_it_measured() {
    let mut table = item(2, &ascii(2));
    table.extend(&item(9, &ascii(9))[..10]);
    assert_eq!(item_sizes(table.as_slice()), [(2, 2)]);
}

#[test]
fn full_and_short_references_are_charged_the_string_they_name() {
    let mut sheet = record(0x00, &[0; 4]);
    sheet.extend(cell(0x07, 1));
    sheet.extend(cell(0x12, 0));
    sheet.extend(cell(0x07, 1));
    let items = [(5, 5), (100, 100)];
    let size = table_size(&items)
        + 2 * text_cell_size(TextCell::Shared, 100, 100)
        + text_cell_size(TextCell::Shared, 5, 5);
    assert_eq!(sheet_text(sheet.as_slice(), &items), (3, size));
}

#[test]
fn other_records_cost_nothing_and_an_unknown_index_costs_its_cell() {
    let mut sheet = record(0x06, &[0; 24]);
    sheet.extend(cell(0x07, 9));
    sheet.extend(record(0x07, &[0; 11]));
    let size = table_size(&[(5, 5)])
        + text_cell_size(TextCell::Inline, 0, 0)
        + text_cell_size(TextCell::Shared, 0, 0);
    assert_eq!(sheet_text(sheet.as_slice(), &[(5, 5)]), (2, size));
}

#[test]
fn a_truncated_sheet_keeps_what_it_counted() {
    let mut sheet = cell(0x07, 0);
    sheet.extend(&cell(0x07, 0)[..6]);
    assert_eq!(
        sheet_text(sheet.as_slice(), &[(7, 7)]),
        (
            1,
            table_size(&[(7, 7)]) + text_cell_size(TextCell::Shared, 7, 7)
        )
    );
}

#[test]
fn an_item_exactly_at_the_record_cap_is_measured_exactly() {
    let characters = 524_285;
    let mut payload = ascii(characters as usize);
    payload.push(0);
    let table = item(characters, &payload);
    assert_eq!(
        item_sizes(table.as_slice()),
        [(u64::from(characters), u64::from(characters))]
    );
    let mut over = ascii(characters as usize);
    over.extend([0, 0]);
    let table = item(characters, &over);
    assert_eq!(
        item_sizes(table.as_slice()),
        [(u64::from(characters), u64::from(characters) * 3)]
    );
}

#[test]
fn an_unpaired_surrogate_takes_the_three_bytes_of_its_replacement_character() {
    let cases: [(&[u16], u64); 3] = [
        (&[0xD800], 3),
        (&[0xDC00, 0xD800], 6),
        (&[0xD800, 0xDC00], 4),
    ];
    for (text, bytes) in cases {
        let table = item(text.len() as u32, &units(text));
        assert_eq!(
            item_sizes(table.as_slice()),
            [(text.len() as u64, bytes)],
            "{text:x?}"
        );
    }
}

#[test]
fn a_reference_field_one_byte_short_of_its_index_costs_nothing() {
    let items = SharedItems::new(vec![(5, 5), (100, 100)]);
    let mut charge = TextCharge::new(&items);
    charge.reference(&[1, 0, 0]);
    assert_eq!((charge.cells, charge.size), (0, 0));
}

#[test]
fn a_reference_field_longer_than_its_index_reads_the_first_four_bytes() {
    let items = SharedItems::new(vec![(5, 5), (100, 100)]);
    let mut charge = TextCharge::new(&items);
    charge.reference(&[1, 0, 0, 0, 9, 9, 9, 9]);
    assert_eq!(
        (charge.cells, charge.size),
        (
            1,
            table_size(&[(5, 5), (100, 100)]) + text_cell_size(TextCell::Shared, 100, 100)
        )
    );
}

#[test]
fn an_item_with_an_odd_body_and_a_count_beyond_it_keeps_its_whole_units_only() {
    let mut table = item(u32::MAX, &[0x78, 0, 0x78]);
    table.extend(item(1, &ascii(1)));
    assert_eq!(item_sizes(table.as_slice()), [(1, 1), (1, 1)]);
}

fn wide(text: &[u16]) -> Vec<u8> {
    let mut out = (text.len() as u32).to_le_bytes().to_vec();
    out.extend(units(text));
    out
}

#[test]
fn every_kind_of_text_cell_is_charged_its_units_and_utf8_length() {
    let text = [0x41, 0xE9, 0x4E2D, 0xD83D, 0xDE00];
    let bytes = 1 + 2 + 3 + 4;
    let cases = [
        (0x06, [vec![0; 8], wide(&text)].concat()),
        (0x08, [vec![0; 8], wide(&text), vec![1, 2, 3]].concat()),
        (0x3E, [vec![0; 9], wide(&text), vec![0; 6]].concat()),
        (0x11, [vec![0; 4], wide(&text)].concat()),
    ];
    for (typ, body) in cases {
        let sheet = record(typ, &body);
        assert_eq!(
            sheet_text(&sheet, &[]),
            (1, text_cell_size(TextCell::Inline, 5, bytes)),
            "record {typ:#x}"
        );
    }
}

#[test]
fn inline_text_is_summed_across_cells_and_not_confused_with_references() {
    let mut sheet = record(0x06, &[vec![0; 8], wide(&[0x78; 7])].concat());
    sheet.extend(record(0x07, &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    sheet.extend(record(0x11, &[vec![0; 4], wide(&[0x78; 5])].concat()));
    let size = text_cell_size(TextCell::Inline, 7, 7)
        + text_cell_size(TextCell::Shared, 0, 0)
        + text_cell_size(TextCell::Inline, 5, 5);
    assert_eq!(sheet_text(&sheet, &[]), (3, size));
}

#[test]
fn an_inline_text_cell_counts_the_units_it_declares_and_no_more() {
    let mut body = vec![0; 8];
    body.extend(2u32.to_le_bytes());
    body.extend(units(&[0x78; 4]));
    assert_eq!(
        sheet_text(&record(0x06, &body), &[]),
        (1, text_cell_size(TextCell::Inline, 2, 2))
    );
}

#[test]
fn an_empty_inline_text_cell_costs_the_cell_and_no_text() {
    let sheet = record(0x06, &[vec![0; 8], wide(&[])].concat());
    assert_eq!(
        sheet_text(&sheet, &[]),
        (1, text_cell_size(TextCell::Inline, 0, 0))
    );
}

#[test]
fn a_text_field_shorter_than_its_declared_length_is_not_charged() {
    let items = SharedItems::default();
    let mut charge = TextCharge::new(&items);
    charge.inline(&[5, 0, 0, 0, 0x78, 0]);
    charge.inline(&[1, 0, 0]);
    assert_eq!((charge.cells, charge.size), (0, 0));
}

#[test]
fn the_total_saturates_instead_of_wrapping() {
    let items = SharedItems::new(vec![(u64::MAX, u64::MAX), (7, 7)]);
    let mut charge = TextCharge::new(&items);
    charge.reference(&0u32.to_le_bytes());
    charge.reference(&1u32.to_le_bytes());
    assert_eq!((charge.cells, charge.size), (2, u64::MAX));
}

#[test]
fn a_sheet_that_names_no_shared_string_does_not_pay_for_the_table() {
    let sheet = record(0x06, &[vec![0; 8], wide(&[0x78; 3])].concat());
    assert_eq!(
        sheet_text(&sheet, &[(1_000, 1_000)]),
        (1, text_cell_size(TextCell::Inline, 3, 3))
    );
}

fn table_of_two_halves() -> SharedItems {
    SharedItems::new(vec![(1 << 63, 0), (1 << 63, 0)])
}

#[test]
fn a_table_larger_than_u64_saturates() {
    let items = table_of_two_halves();
    let mut charge = TextCharge::new(&items);
    charge.reference(&u32::MAX.to_le_bytes());
    assert_eq!(charge.size, u64::MAX);
}

#[test]
fn a_table_added_to_a_charged_sheet_saturates() {
    let items = table_of_two_halves();
    let mut charge = TextCharge::new(&items);
    charge.inline(&[1, 0, 0, 0, 0x78, 0]);
    charge.reference(&u32::MAX.to_le_bytes());
    assert_eq!(charge.size, u64::MAX);
}
