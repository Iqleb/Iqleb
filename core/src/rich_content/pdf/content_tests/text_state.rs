use super::*;

fn leading_error(content: &str) -> SafetyCode {
    parse_pdf(
        &font_pdf(content, &[HELVETICA]),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect_err("leading page refuses")
    .code()
}

fn assert_page_lines(content: &str, expected: &[&str]) {
    assert_eq!(page_lines(content), expected, "{content}");
}

#[test]
fn tl_and_t_star_place_the_third_line_below_a_note_between_the_lines() {
    let content = format!(
        "BT /F1 12 Tf 30 TL 72 700 Td (first) Tj T* (third) Tj ET{}",
        note(685, "second")
    );
    assert_page_lines(&content, &["first", "second", "third"]);
}

#[test]
fn tl_and_the_quote_operator_place_the_third_line_below_a_note() {
    let content = format!(
        "BT /F1 12 Tf 30 TL 72 700 Td (first) Tj (third) ' ET{}",
        note(685, "second")
    );
    assert_page_lines(&content, &["first", "second", "third"]);
}

#[test]
fn the_double_quote_operator_moves_by_the_leading_and_sets_the_spacing() {
    let content = format!(
        "BT /F1 12 Tf 30 TL 72 700 Td (first) Tj 0 0 (third) \" ET{}",
        note(685, "second")
    );
    assert_page_lines(&content, &["first", "second", "third"]);
}

#[test]
fn td_sets_the_leading_that_t_star_uses() {
    let content = format!(
        "BT /F1 12 Tf 72 700 Td (first) Tj 0 -30 TD (mid) Tj T* (last) Tj ET{}",
        note(655, "second")
    );
    assert_page_lines(&content, &["first", "mid", "second", "last"]);
    let up = format!(
        "BT /F1 12 Tf 72 700 Td 0 20 TD (a) Tj T* (b) Tj ET{}",
        note(710, "between")
    );
    assert_page_lines(&up, &["b", "a", "between"]);
}

#[test]
fn without_a_leading_the_next_line_stays_on_the_same_baseline() {
    let content = "BT /F1 12 Tf 72 700 Td (aaa) Tj T* 22 0 Td (bbb) Tj ET";
    assert_page_lines(content, &["aaa bbb"]);
    let quote = "BT /F1 12 Tf 72 700 Td (aaa) Tj ET BT /F1 12 Tf 94 700 Td (bbb) ' ET";
    assert_eq!(leading_error(quote), SafetyCode::UnsupportedFeature);
}

#[test]
fn the_leading_is_saved_by_q_and_restored_by_q() {
    let content = format!(
        "BT /F1 12 Tf 72 700 Td 20 TL (a) Tj q 40 TL Q T* (b) Tj ET{}",
        note(665, "between")
    );
    assert_page_lines(&content, &["a", "b", "between"]);
    let inside = format!(
        "BT /F1 12 Tf 72 700 Td 20 TL (a) Tj q 40 TL T* (b) Tj Q ET{}",
        note(680, "between")
    );
    assert_page_lines(&inside, &["a", "between", "b"]);
    let after = format!(
        "BT /F1 12 Tf 72 700 Td 40 TL (a) Tj q 10 TL Q q Q T* (b) Tj ET{}",
        note(680, "between")
    );
    assert_page_lines(&after, &["a", "between", "b"]);
}

#[test]
fn the_leading_persists_across_text_objects() {
    let content = format!(
        "BT /F1 12 Tf 30 TL ET BT /F1 12 Tf 72 700 Td (a) Tj T* (b) Tj ET{}",
        note(685, "between")
    );
    assert_page_lines(&content, &["a", "between", "b"]);
}

#[test]
fn a_form_starts_with_a_leading_of_zero() {
    let page = "BT /F1 12 Tf 30 TL ET /Fm1 Do";
    let form = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (aaa) Tj T* 22 0 Td (bbb) Tj ET";
    let document = format!("{:?}", form_document(&one_form_pdf(page, "", form)));
    assert!(document.contains("\"aaa bbb\""), "{document}");
}

#[test]
fn the_leading_is_scaled_by_the_vertical_text_scale_and_the_ctm() {
    let tm = format!(
        "BT /F1 6 Tf 2 0 0 2 72 700 Tm 20 TL (first) Tj T* (third) Tj ET{}",
        note(675, "second")
    );
    assert_page_lines(&tm, &["first", "second", "third"]);
    let cm = format!(
        "q 2 0 0 2 0 0 cm BT /F1 6 Tf 36 350 Td 20 TL (first) Tj T* (third) Tj ET Q{}",
        note(675, "second")
    );
    assert_page_lines(&cm, &["first", "second", "third"]);
}

#[test]
fn a_negative_or_fractional_leading_moves_the_line() {
    let negative = format!(
        "BT /F1 12 Tf 72 700 Td -20 TL (mid) Tj T* (top) Tj ET{}",
        note(710, "marker")
    );
    assert_page_lines(&negative, &["top", "marker", "mid"]);
    let fractional = format!(
        "BT /F1 12 Tf 31.5 TL 72 700 Td (first) Tj T* (third) Tj ET{}",
        note(684, "second")
    );
    assert_page_lines(&fractional, &["first", "second", "third"]);
}

#[test]
fn a_malformed_leading_operand_is_refused() {
    for content in ["BT TL ET", "BT (a) TL ET", "BT 1 (a) TL ET", "BT /F1 TL ET"] {
        assert_eq!(leading_error(content), SafetyCode::Malformed, "{content}");
    }
}

#[test]
fn a_font_selected_with_size_zero_is_accepted_when_nothing_visible_is_shown_at_it() {
    for content in [
        "BT /F1 0 Tf ET BT /F1 12 Tf 72 700 Td (Visible text) Tj ET",
        "BT /F1 0 Tf 72 700 Td ( ) Tj /F1 12 Tf (Visible text) Tj ET",
        "BT /F1 0 Tf 72 700 Td () Tj /F1 12 Tf (Visible text) Tj ET",
    ] {
        assert_eq!(
            page_text(&size_zero_pdf(content)),
            "Visible text",
            "{content}"
        );
    }
}

#[test]
fn visible_text_shown_at_size_zero_is_refused_naming_the_size_and_page() {
    let error = parse_pdf(
        &size_zero_pdf("BT /F1 0 Tf 72 700 Td (Hidden) Tj ET"),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .unwrap_err();
    assert_eq!(error.code(), SafetyCode::UnsupportedFeature);
    assert!(
        error.detail().contains("size 0 on page 1"),
        "{}",
        error.detail()
    );
}

#[test]
fn an_out_of_range_font_size_is_refused_naming_the_size() {
    for (size, shown) in [("-1", "-1"), ("1001", "1001"), ("-0.5", "-0.5")] {
        let error = parse_pdf(
            &size_zero_pdf(&format!("BT /F1 {size} Tf ET")),
            &ProcessingLimits::default(),
            &WorkControl::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), SafetyCode::UnsupportedFeature);
        assert!(
            error.detail().contains(&format!("font size {shown} ")),
            "{}",
            error.detail()
        );
    }
}
