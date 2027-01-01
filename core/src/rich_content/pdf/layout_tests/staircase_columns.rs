use super::super::test_support::*;
use super::super::*;

fn columns(offset: f64) -> Vec<u8> {
    let mut content = String::new();
    for row in 0..8 {
        let y = 700.0 - 24.0 * f64::from(row);
        content += &format!(
            "BT /F1 12 Tf 72 {y} Td (LEFT line {} aaaa) Tj ET BT /F1 12 Tf 320 {} Td (RIGHT line {} bbbb) Tj ET ",
            row + 1,
            y - offset,
            row + 1
        );
    }
    font_pdf(&content, &[HELVETICA])
}

#[test]
fn columns_offset_by_about_one_line_height_read_left_column_then_right() {
    for offset in [10.0, 10.5, 11.0, 11.5, 11.9, 12.0, 14.0] {
        let text = converts(&columns(offset));
        let left = text.find("LEFT line 8 aaaa").expect("left column");
        let right = text.find("RIGHT line 1 bbbb").expect("right column");
        assert!(left < right, "offset {offset}");
        assert!(
            text.find("LEFT line 1 aaaa") < text.find("LEFT line 2 aaaa"),
            "offset {offset}"
        );
    }
}

#[test]
fn a_letter_with_right_aligned_date_and_closing_still_converts() {
    let content = line(72, 740, "Dear Bob,")
        + &line(400, 725, "March 3, 2026")
        + &line(72, 710, "Body text line one")
        + &line(400, 695, "Sincerely")
        + &line(72, 680, "Body two");
    let text = converts(&font_pdf(&content, &[HELVETICA]));
    assert!(text.contains("Body two"), "{text}");
}

fn placed(items: &[(f64, f64, f64, &str)]) -> Vec<u8> {
    let content: String = items
        .iter()
        .map(|(x, y, size, text)| format!("BT /F1 {size} Tf {x} {y} Td ({text}) Tj ET "))
        .collect();
    font_pdf(&content, &[HELVETICA])
}

fn sides(text: &str) -> String {
    let mut found: Vec<(usize, char)> = text
        .match_indices("HHHH")
        .map(|(at, _)| (at, 'L'))
        .chain(text.match_indices("OOOO").map(|(at, _)| (at, 'R')))
        .collect();
    found.sort();
    found.into_iter().map(|(_, side)| side).collect()
}

fn alternating(right_x: f64, size: f64, right_size: f64, pairs: u32) -> Vec<u8> {
    let items: Vec<(f64, f64, f64, &str)> = (0..pairs)
        .flat_map(|row| {
            let y = 700.0 - 48.0 * f64::from(row);
            [
                (72.0, y, size, "HHHH"),
                (right_x, y - 24.0, right_size, "OOOO"),
            ]
        })
        .collect();
    placed(&items)
}

#[test]
fn pieces_a_little_less_than_two_line_heights_apart_are_not_columns() {
    let text = converts(&alternating(124.7, 12.0, 12.0, 8));
    assert_eq!(sides(&text), "LR".repeat(8));
}

#[test]
fn pieces_exactly_two_line_heights_apart_are_not_columns() {
    let text = converts(&alternating(120.88, 10.0, 10.0, 8));
    assert_eq!(sides(&text), "LR".repeat(8));
}

#[test]
fn the_larger_font_of_two_pieces_sets_how_far_apart_they_must_be() {
    let text = converts(&alternating(160.0, 20.0, 6.0, 8));
    assert_eq!(sides(&text), "LR".repeat(8));
}

#[test]
fn exactly_six_lines_in_a_staircase_are_refused() {
    assert!(refusal(&alternating(320.0, 12.0, 12.0, 3)).contains("side by side"));
}

#[test]
fn a_run_of_far_apart_lines_is_counted_again_after_a_line_in_the_same_column() {
    let items = [
        (72.0, 700.0, 12.0, "HHHH"),
        (320.0, 688.0, 12.0, "OOOO"),
        (72.0, 676.0, 12.0, "HHHH"),
        (320.0, 664.0, 12.0, "OOOO"),
        (72.0, 652.0, 12.0, "HHHH"),
        (72.0, 628.0, 12.0, "HHHH"),
        (320.0, 616.0, 12.0, "OOOO"),
        (72.0, 604.0, 12.0, "HHHH"),
        (320.0, 592.0, 12.0, "OOOO"),
        (72.0, 580.0, 12.0, "HHHH"),
    ];
    let text = converts(&placed(&items));
    assert_eq!(sides(&text), "LRLRLLRLRL");
}

fn columns_under_a_heading(size: f64, pitch: f64, offset: f64) -> Vec<u8> {
    let mut content = String::from(
        "BT /F1 18 Tf 72 740 Td (A heading that spans more than half of the page width) Tj ET ",
    );
    for row in 0..8 {
        let y = 700.0 - pitch * f64::from(row);
        content += &format!(
            "BT /F1 {size} Tf 72 {y} Td (LEFT line {} of the first column) Tj ET BT /F1 {size} Tf 320 {} Td (RIGHT line {} of the second column) Tj ET ",
            row + 1,
            y - offset,
            row + 1
        );
    }
    font_pdf(&content, &[HELVETICA])
}

#[test]
fn columns_under_a_heading_offset_by_about_one_line_height_are_never_interleaved() {
    for offset in [6.0, 8.0, 9.0, 10.0, 11.0] {
        let data = columns_under_a_heading(9.0, 12.0, offset);
        let text = match document_text(&data, &ProcessingLimits::default()) {
            Ok(text) => text,
            Err(error) => {
                assert!(
                    error.to_string().contains("side by side"),
                    "offset {offset}: {error}"
                );
                continue;
            }
        };
        let heading = text.find("A heading").expect("heading");
        let left = text.find("LEFT line 8").expect("left column");
        let right = text.find("RIGHT line 1").expect("right column");
        assert!(heading < left && left < right, "offset {offset}: {text}");
    }
}
