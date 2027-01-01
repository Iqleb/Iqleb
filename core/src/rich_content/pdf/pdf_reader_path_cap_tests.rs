use super::test_support::*;
use super::*;

const RECTANGLES: usize = 3;
const EXTRA_SEGMENTS: usize = 10;

fn one_stroked_path(rectangles: usize, segments: usize) -> Vec<u8> {
    let mut content = String::new();
    for _ in 0..rectangles {
        content.push_str("10 10 20 10 re ");
    }
    for index in 0..segments {
        let y = 1 + index % 700;
        content.push_str(&format!("0 {y} m 50 {y} l "));
    }
    content.push_str("S ");
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

#[test]
fn a_path_keeps_segments_and_rectangles_only_up_to_the_page_cap() {
    let segments = MAX_PAGE_RULES + EXTRA_SEGMENTS;
    RULE_STEPS.set(0);
    converts(&one_stroked_path(RECTANGLES, segments));
    let collected = RECTANGLES + segments;
    let emitted = 4 * RECTANGLES + (MAX_PAGE_RULES - RECTANGLES);
    assert_eq!(RULE_STEPS.get(), collected + emitted);
}

const TEXT: &str = "BT /F1 12 Tf 36 700 Td (x) Tj ET ";

fn drawing_needs(drawing: &str) -> u64 {
    let content = format!("{TEXT}{drawing}");
    retained_needed(&font_pdf(&content, &[HELVETICA_WIN_ANSI]))
}

fn many_lines(prefix: &str) -> String {
    let mut drawing = prefix.to_string();
    for index in 0..MAX_PAGE_RULES {
        let y = 1 + index % 700;
        drawing.push_str(&format!("0 {y} m 50 {y} l S "));
    }
    drawing
}

fn lines_kept(prefix: &str) -> bool {
    let clipped = drawing_needs(&many_lines("0 0 001 001 re W n 200 200 50 50 re n "));
    drawing_needs(&many_lines(prefix)) - clipped > 100_000
}

#[test]
fn retained_rules_are_charged_to_the_retained_byte_budget() {
    assert!(lines_kept("0 0 612 792 re W n "));
}

#[test]
fn a_clip_ends_with_the_path_that_set_it() {
    assert!(lines_kept("0 0 612 792 re W n 200 200 50 50 re n "));
}

#[test]
fn a_path_of_two_rectangles_does_not_set_a_clip() {
    assert!(lines_kept("0 0 001 001 re 200 200 50 50 re W n "));
}
