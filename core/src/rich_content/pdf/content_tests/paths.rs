use super::*;

const POINT: i64 = 12_700;
const PAGE_HEIGHT: i64 = 792 * POINT;

fn rules_of(content: &str) -> Vec<Rule> {
    COLLECTED_RULES.with(|rules| rules.borrow_mut().clear());
    converts(&font_pdf(content, &[HELVETICA_WIN_ANSI]));
    COLLECTED_RULES.with(|rules| rules.borrow()[0].clone())
}

fn horizontal(x: i64, y: i64, length: i64) -> Rule {
    Rule {
        axis: RuleAxis::Horizontal,
        x_emu: x * POINT,
        y_emu: PAGE_HEIGHT - y * POINT,
        length_emu: length * POINT,
    }
}

fn vertical(x: i64, top: i64, length: i64) -> Rule {
    Rule {
        axis: RuleAxis::Vertical,
        x_emu: x * POINT,
        y_emu: PAGE_HEIGHT - top * POINT,
        length_emu: length * POINT,
    }
}

#[test]
fn a_stroked_horizontal_or_vertical_line_is_one_rule() {
    assert_eq!(rules_of("72 700 m 272 700 l S"), [horizontal(72, 700, 200)]);
    assert_eq!(rules_of("72 700 m 72 500 l S"), [vertical(72, 700, 200)]);
}

#[test]
fn a_slanted_line_and_a_curve_are_not_rules() {
    assert!(rules_of("72 700 m 172 650 l S").is_empty());
    assert!(rules_of("72 700 m 100 700 150 650 172 650 c S").is_empty());
}

#[test]
fn a_stroked_rectangle_is_four_rules() {
    let rules = rules_of("100 600 200 50 re S");
    assert_eq!(rules.len(), 4);
    for expected in [
        horizontal(100, 600, 200),
        horizontal(100, 650, 200),
        vertical(100, 650, 50),
        vertical(300, 650, 50),
    ] {
        assert!(rules.contains(&expected), "{expected:?}");
    }
}

#[test]
fn a_closing_stroke_adds_the_closing_edge() {
    assert_eq!(rules_of("10 10 m 60 10 l 60 40 l 10 40 l s").len(), 4);
    assert_eq!(rules_of("10 10 m 60 10 l 60 40 l 10 40 l S").len(), 3);
}

#[test]
fn only_thin_filled_rectangles_are_rules() {
    assert_eq!(
        rules_of("100 600 200 1 re f"),
        [Rule {
            axis: RuleAxis::Horizontal,
            x_emu: 100 * POINT,
            y_emu: PAGE_HEIGHT - 600 * POINT - POINT / 2,
            length_emu: 200 * POINT,
        }]
    );
    assert_eq!(
        rules_of("100 500 1 200 re f"),
        [Rule {
            axis: RuleAxis::Vertical,
            x_emu: 100 * POINT + POINT / 2,
            y_emu: PAGE_HEIGHT - 700 * POINT,
            length_emu: 200 * POINT,
        }]
    );
    assert!(rules_of("100 600 200 50 re f").is_empty());
    assert!(rules_of("100 600 3 3 re f").is_empty());
}

#[test]
fn a_painted_path_with_no_axis_aligned_edge_is_not_collected() {
    assert!(rules_of("10 10 m 50 40 l 90 10 l f").is_empty());
    assert!(rules_of("10 10 m 60 10 l n").is_empty());
}

#[test]
fn the_current_matrix_places_a_rule_in_page_space() {
    assert_eq!(
        rules_of("q 2 0 0 2 10 20 cm 0 0 m 50 0 l S Q"),
        [horizontal(10, 20, 100)]
    );
    assert_eq!(
        rules_of("q 1 0 0 -1 0 792 cm 0 92 m 50 92 l S Q"),
        [horizontal(0, 700, 50)]
    );
}

#[test]
fn a_rectangular_clip_trims_rules_until_the_state_is_restored() {
    assert_eq!(
        rules_of("q 100 100 100 100 re W n 50 150 m 250 150 l S Q"),
        [horizontal(100, 150, 100)]
    );
    assert!(rules_of("q 100 100 100 100 re W n 50 300 m 250 300 l S Q").is_empty());
    assert_eq!(
        rules_of("q 100 100 100 100 re W n Q 50 150 m 250 150 l S"),
        [horizontal(50, 150, 200)]
    );
}

#[test]
fn rules_outside_the_page_are_dropped_and_overhang_is_trimmed() {
    assert!(rules_of("0 900 m 500 900 l S").is_empty());
    assert_eq!(
        rules_of("-100 700 m 100 700 l S"),
        [horizontal(0, 700, 100)]
    );
}

#[test]
fn the_page_keeps_at_most_the_rule_cap_and_still_converts() {
    let many = MAX_PAGE_RULES * 2;
    let lines = "0 10 m 10 10 l S ".repeat(many);
    assert_eq!(rules_of(&lines).len(), MAX_PAGE_RULES);
    let one_path = format!("0 10 m {}S", "10 10 l 20 10 l ".repeat(many / 2));
    assert_eq!(rules_of(&one_path).len(), MAX_PAGE_RULES);
}

#[test]
fn collecting_rules_does_not_change_the_text() {
    let text = line(72, 700, "Kept");
    let plain = converts(&font_pdf(&text, &[HELVETICA_WIN_ANSI]));
    let ruled = converts(&font_pdf(
        &format!("72 690 m 272 690 l S 100 600 200 50 re S {text}"),
        &[HELVETICA_WIN_ANSI],
    ));
    assert_eq!(plain, ruled);
}
