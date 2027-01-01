use super::super::test_support::*;
use super::header_over_joined_cells::tables;

fn cells(y: i32, first: &str, second: &str) -> String {
    line(72, y, first) + &line(120, y, second)
}

fn body(top: i32) -> String {
    cells(top, "Alpha", "42") + &cells(top - 20, "Beta", "7")
}

#[test]
fn a_joined_row_below_a_table_at_its_row_pitch_is_its_last_row() {
    let content = cells(700, "Name", "Value") + &body(680) + &cells(640, "Gamma", "19");
    let (order, grids) = tables(&content);
    assert_eq!(order, ["table"]);
    assert_eq!(grids[0].len(), 4);
    assert_eq!(grids[0][3], ["Gamma", "19"]);
}

#[test]
fn a_joined_row_above_a_table_at_its_row_pitch_is_its_first_row() {
    let content = cells(700, "Gamma", "19") + &body(680) + &cells(640, "Delta", "5");
    let (order, grids) = tables(&content);
    assert_eq!(order, ["table"]);
    assert_eq!(grids[0][0], ["Gamma", "19"]);
    assert_eq!(grids[0].len(), 4);
}

#[test]
fn a_joined_row_half_a_text_height_off_the_pitch_joins_and_further_stays_a_paragraph() {
    let near = cells(700, "Name", "Value") + &body(680) + &cells(634, "Gamma", "19");
    assert_eq!(tables(&near).1[0].len(), 4);
    let far = cells(700, "Name", "Value") + &body(680) + &cells(633, "Gamma", "19");
    let (order, grids) = tables(&far);
    assert_eq!(order, ["table", "Gamma 19"]);
    assert_eq!(grids[0].len(), 3);
}

#[test]
fn a_joined_row_with_more_words_than_columns_stays_a_paragraph() {
    let content = cells(700, "Name", "Value") + &body(680) + &cells(640, "Gamma", "19 more");
    let (order, grids) = tables(&content);
    assert_eq!(order, ["table", "Gamma 19 more"]);
    assert_eq!(grids[0].len(), 3);
}

#[test]
fn a_joined_row_that_shares_its_line_with_other_text_is_not_split() {
    let below = cells(700, "Name", "Value")
        + &body(680)
        + &cells(640, "Gamma", "19")
        + &line(300, 640, "x");
    assert!(refusal(&font_pdf(&below, &[HELVETICA])).contains("side by side"));
    let above =
        cells(700, "Gamma", "19") + &line(300, 700, "x") + &body(680) + &cells(640, "Delta", "5");
    let (order, grids) = tables(&above);
    assert_eq!(order, ["Gamma 19", "x", "table"]);
    assert_eq!(grids[0].len(), 3);
}

#[test]
fn a_joined_row_whose_words_miss_the_columns_stays_a_paragraph() {
    let content = cells(700, "Name", "Value") + &body(680) + &line(160, 640, "Gamma 19");
    let (order, grids) = tables(&content);
    assert_eq!(order, ["table", "Gamma 19"]);
    assert_eq!(grids[0].len(), 3);
}

#[test]
fn a_joined_row_with_fewer_words_than_columns_stays_a_paragraph() {
    let row = |y, first, second, third| cells(y, first, second) + &line(200, y, third);
    let content = row(700, "Name", "Value", "Note")
        + &row(680, "Alpha", "42", "a")
        + &row(660, "Beta", "7", "b")
        + &cells(640, "Gamma", "19");
    let (order, grids) = tables(&content);
    assert_eq!(order, ["table", "Gamma 19"]);
    assert_eq!(grids[0].len(), 3);
}
