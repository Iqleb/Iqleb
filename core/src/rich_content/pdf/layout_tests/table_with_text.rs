use super::super::test_support::*;
use super::fixtures::assert_side_by_side;

fn grid(top: i32) -> String {
    let mut content = String::new();
    for (row, cells) in [["A1", "B1", "C1"], ["A2", "B2", "C2"], ["A3", "B3", "C3"]]
        .iter()
        .enumerate()
    {
        for (column, cell) in cells.iter().enumerate() {
            content += &line(72 + 100 * column as i32, top - 20 * row as i32, cell);
        }
    }
    content
}

fn list(marker_gap: i32) -> String {
    let mut content = line(72, 740, "Company Report");
    for number in 1..=5 {
        let y = 700 - 20 * number;
        content += &line(72, y, &format!("{number}."));
        content += &line(
            72 + marker_gap,
            y,
            &format!("Item number {number} with some text"),
        );
    }
    content
}

#[test]
fn a_title_line_before_a_grid_reads_as_a_paragraph_then_a_table() {
    let content = line(72, 740, "Sales report") + &grid(700);
    assert_eq!(page_lines(&content), ["Sales report", "table"]);
}

#[test]
fn a_note_after_a_grid_reads_as_a_table_then_a_paragraph() {
    let content = grid(700) + &line(72, 600, "End of report");
    assert_eq!(page_lines(&content), ["table", "End of report"]);
}

#[test]
fn a_heading_before_a_number_column_reads_as_a_paragraph_then_a_table() {
    assert_eq!(page_lines(&list(24)), ["Company Report", "table"]);
}

#[test]
fn a_marker_within_one_and_a_half_ems_stays_a_list_of_paragraphs() {
    let paragraphs = page_lines(&list(18));
    assert_eq!(paragraphs.len(), 6);
    assert!(!paragraphs.contains(&"table".to_owned()));
}

#[test]
fn a_grid_alone_is_one_table() {
    assert_eq!(page_lines(&grid(700)), ["table"]);
}

#[test]
fn two_prose_columns_that_match_row_for_row_stay_refused() {
    let mut content = line(72, 740, "Title");
    for row in 0..3 {
        let y = 700 - 20 * row;
        content += &line(72, y, "Left column prose that runs long here");
        content += &line(250, y, "Right column prose that runs long here");
    }
    assert_side_by_side(&font_pdf(&content, &[HELVETICA]));
}

#[test]
fn a_left_and_right_header_line_over_prose_stays_refused() {
    let content =
        line(72, 740, "Report") + &line(450, 740, "2026-11-05") + &line(72, 700, "Body text");
    assert_side_by_side(&font_pdf(&content, &[HELVETICA]));
}

#[test]
fn a_header_row_at_both_margins_over_several_lines_stays_refused() {
    let content = line(72, 740, "Report")
        + &line(450, 740, "2026-11-05")
        + &line(72, 700, "Body one")
        + &line(72, 680, "Body two");
    assert_side_by_side(&font_pdf(&content, &[HELVETICA]));
}

#[test]
fn a_shorter_row_below_a_grid_stays_refused() {
    let content = grid(700) + &line(72, 620, "Total") + &line(172, 620, "9");
    assert_side_by_side(&font_pdf(&content, &[HELVETICA]));
}
