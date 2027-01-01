use super::super::test_support::*;
use super::fixtures::assert_side_by_side;

fn words(label: &str, number: usize) -> String {
    format!("{label} line {number} of prose")
}

fn column(x: i32, top: i32, label: &str, count: usize) -> String {
    (0..count)
        .map(|row| line(x, top - 14 * row as i32, &words(label, row + 1)))
        .collect()
}

fn expected(label: &str, count: usize) -> Vec<String> {
    (1..=count).map(|number| words(label, number)).collect()
}

#[test]
fn staggered_two_column_prose_reads_left_column_then_right() {
    let content = column(72, 700, "Left", 8) + &column(330, 693, "Right", 8);
    let mut want = expected("Left", 8);
    want.extend(expected("Right", 8));
    assert_eq!(page_lines(&content), want);
}

#[test]
fn the_order_does_not_depend_on_which_column_is_drawn_first() {
    let content = column(330, 693, "Right", 8) + &column(72, 700, "Left", 8);
    let mut want = expected("Left", 8);
    want.extend(expected("Right", 8));
    assert_eq!(page_lines(&content), want);
}

#[test]
fn staggered_three_column_prose_reads_each_column_in_turn() {
    let content =
        column(72, 700, "Left", 6) + &column(232, 693, "Middle", 6) + &column(392, 686, "Right", 6);
    let mut want = expected("Left", 6);
    want.extend(expected("Middle", 6));
    want.extend(expected("Right", 6));
    assert_eq!(page_lines(&content), want);
}

#[test]
fn a_full_width_heading_reads_before_staggered_columns() {
    let heading = "A heading that runs across the whole width of the page for sure";
    let content =
        line(72, 740, heading) + &column(72, 700, "Left", 6) + &column(330, 693, "Right", 6);
    let mut want = vec![heading.to_owned()];
    want.extend(expected("Left", 6));
    want.extend(expected("Right", 6));
    assert_eq!(page_lines(&content), want);
}

#[test]
fn row_aligned_columns_stay_a_table() {
    let content = column(72, 700, "Left", 8) + &column(330, 700, "Right", 8);
    assert_eq!(page_lines(&content), ["table"]);
}

#[test]
fn staggered_columns_of_two_lines_still_refuse() {
    let content = column(72, 700, "Left", 2) + &column(330, 693, "Right", 2);
    assert_side_by_side(&font_pdf(&content, &[HELVETICA]));
}

#[test]
fn blocks_that_do_not_share_vertical_space_keep_their_order_down_the_page() {
    let content = column(330, 500, "Right", 5) + &column(72, 700, "Left", 5);
    let mut want = expected("Left", 5);
    want.extend(expected("Right", 5));
    assert_eq!(page_lines(&content), want);
}

#[test]
fn columns_that_line_up_on_half_the_rows_stay_refused() {
    let content = column(72, 700, "Left", 8)
        + &line(330, 700, &words("Right", 1))
        + &line(330, 686, &words("Right", 2))
        + &line(330, 665, &words("Right", 3))
        + &line(330, 651, &words("Right", 4));
    assert_side_by_side(&font_pdf(&content, &[HELVETICA]));
}

#[test]
fn a_short_column_that_overlaps_the_end_of_the_other_stays_refused() {
    let content = column(72, 700, "Left", 8) + &column(330, 595, "Right", 4);
    assert_side_by_side(&font_pdf(&content, &[HELVETICA]));
}

#[test]
fn a_page_number_in_the_gutter_keeps_the_page_refused() {
    let content = column(72, 700, "Left", 8) + &column(330, 693, "Right", 8) + &line(296, 60, "7");
    assert_side_by_side(&font_pdf(&content, &[HELVETICA]));
}

#[test]
fn a_grid_beside_staggered_prose_keeps_refusing() {
    let mut content = column(400, 693, "Right", 6);
    for row in 0..3 {
        for (cell, name) in ["A", "B", "C"].iter().enumerate() {
            content += &line(
                72 + 90 * cell as i32,
                700 - 20 * row,
                &format!("{name}{row}"),
            );
        }
    }
    assert_side_by_side(&font_pdf(&content, &[HELVETICA]));
}

#[test]
fn a_single_column_with_indented_lines_keeps_its_order() {
    let mut content = String::new();
    let mut want = Vec::new();
    for row in 0..8 {
        let x = if row % 2 == 1 { 108 } else { 72 };
        let text = format!("Paragraph line {row} text");
        content += &line(x, 700 - 24 * row, &text);
        want.push(text);
    }
    assert_eq!(page_lines(&content), want);
}

#[test]
fn a_numbered_list_keeps_its_order() {
    let mut content = String::new();
    let mut want = Vec::new();
    for number in 1..=6 {
        let y = 700 - 24 * number;
        content += &line(72, y, &format!("{number}."));
        content += &line(90, y, &format!("Item number {number} with some text"));
        want.push(format!("Item number {number} with some text"));
    }
    assert_eq!(page_lines(&content), want);
}
