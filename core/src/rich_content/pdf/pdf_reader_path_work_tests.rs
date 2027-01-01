use super::test_support::*;
use super::*;

const FEW: usize = 64;

fn rectangles(count: usize) -> Vec<u8> {
    let content = (0..count)
        .map(|index| format!("{} {} 20 10 re S ", 10 + index % 20, 10 + index % 700))
        .collect::<String>();
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn segments(count: usize) -> Vec<u8> {
    let content = (0..count)
        .map(|index| format!("0 {} m 50 {} l S ", 1 + index % 700, 1 + index % 700))
        .collect::<String>();
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn path_steps(data: &[u8]) -> usize {
    RULE_STEPS.set(0);
    converts(data);
    RULE_STEPS.get()
}

#[test]
fn path_collection_work_is_linear_in_the_rectangles_of_a_page() {
    assert_linear(FEW, 16, |count| path_steps(&rectangles(count)));
}

#[test]
fn path_collection_work_is_linear_in_the_segments_of_a_page() {
    assert_linear(FEW, 16, |count| path_steps(&segments(count)));
}

#[test]
fn path_collection_work_stays_linear_past_the_rule_cap() {
    assert_linear(MAX_PAGE_RULES / 2, 16, |count| path_steps(&segments(count)));
}
