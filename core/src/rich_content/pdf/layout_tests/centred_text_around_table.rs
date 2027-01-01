use super::super::test_support::*;
use super::header_over_joined_cells::tables;
use super::real_piece_positions::{numbers, sheet, text_at};

#[test]
fn a_title_centred_above_and_a_number_centred_below_a_table_stay_paragraphs() {
    let content = text_at(120.0, 740, "Sheet1") + &sheet(&numbers(8)) + &text_at(120.0, 60, "1");
    let (order, grids) = tables(&content);
    assert_eq!(order, ["Sheet1", "table", "1"]);
    assert_eq!(grids[0].len(), 9);
}

#[test]
fn text_inside_the_width_and_between_the_rows_of_a_table_stays_refused() {
    let content = sheet(&numbers(8)) + &text_at(120.0, 679, "note");
    let pdf = font_pdf(&content, &[HELVETICA]);
    assert!(refusal(&pdf).contains("side by side"));
}

#[test]
fn a_bulleted_list_under_a_centred_title_is_not_read_as_a_table() {
    let mut content = text_at(120.0, 740, "Findings");
    for (row, item) in [
        "First finding item",
        "Second finding item",
        "Third finding item",
    ]
    .iter()
    .enumerate()
    {
        let y = 700 - 14 * row as i32;
        content += &text_at(57.7, y, "-");
        content += &text_at(82.6, y, item);
    }
    let (order, grids) = tables(&content);
    assert!(grids.is_empty(), "{order:?}");
}
