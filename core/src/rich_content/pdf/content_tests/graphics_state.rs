use super::*;

fn defect_pdf(streams: &[&str], form: &str) -> Vec<u8> {
    let contents = (0..streams.len())
        .map(|index| format!("{} 0 R", 10 + index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut data = format!(
        "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> /XObject << /Fm1 7 0 R /Bad 8 0 R >> >> /Contents [{contents}] >>\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n7 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Length {} >>\nstream\n{form}\nendstream\nendobj\n8 0 obj\n<< /Type /XObject /Subtype /PS /Length 0 >>\nstream\n\nendstream\nendobj\n",
        form.len()
    )
    .into_bytes();
    for (index, stream) in streams.iter().enumerate() {
        data.extend_from_slice(
            format!(
                "{} 0 obj\n<< /Length {} >>\nstream\n{stream}\nendstream\nendobj\n",
                10 + index,
                stream.len()
            )
            .as_bytes(),
        );
    }
    data.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    data
}

pub(super) fn defect_result(streams: &[&str], form: &str) -> Result<Vec<String>, SafetyError> {
    parse_pdf(
        &defect_pdf(streams, form),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .map(|report| page_order(&report, 0))
}

fn defect_text(streams: &[&str], form: &str) -> Vec<String> {
    defect_result(streams, form).expect("the harmless content-stream defect is tolerated")
}

#[test]
fn a_surplus_restore_is_ignored_wherever_it_stands() {
    let text = line(72, 700, "Kept");
    for content in [
        format!("Q {text}"),
        format!("q Q Q {text}"),
        format!("q 1 0 0 1 0 0 cm Q {text} Q"),
        format!("{} {text}", "Q ".repeat(500)),
        format!("{text} Q Q"),
    ] {
        assert_eq!(defect_text(&[&content], ""), ["Kept"], "{content}");
    }
}

#[test]
fn a_surplus_restore_inside_a_form_is_ignored() {
    let text = line(72, 700, "Form text");
    let form = format!("Q Q {text}");
    assert_eq!(defect_text(&["q /Fm1 Do Q Q"], &form), ["Form text"]);
}

#[test]
fn a_surplus_restore_in_a_later_contents_stream_is_ignored() {
    let text = line(72, 700, "Second");
    assert_eq!(
        defect_text(&["q Q", &format!("Q Q {text}")], ""),
        ["Second"]
    );
}

#[test]
fn a_save_left_open_by_one_contents_stream_may_be_closed_by_the_next() {
    let first = line(72, 700, "First");
    let second = line(72, 680, "Second");
    assert_eq!(
        defect_text(&[&format!("q {first}"), &format!("{second} Q")], ""),
        ["First", "Second"]
    );
    assert_eq!(
        defect_text(&[&format!("q q {first}"), &format!("Q {second} Q")], ""),
        ["First", "Second"]
    );
}

#[test]
fn a_save_or_text_object_still_open_at_the_end_is_closed_implicitly() {
    let text = line(72, 700, "Kept");
    for content in [
        format!("q {text}"),
        format!("q q q {text}"),
        "BT /F1 12 Tf 72 700 Td (Kept) Tj".to_owned(),
        "q BT /F1 12 Tf 72 700 Td (Kept) Tj".to_owned(),
        format!("q q {text} Q"),
    ] {
        assert_eq!(defect_text(&[&content], ""), ["Kept"], "{content}");
    }
}

#[test]
fn an_open_text_object_may_continue_into_the_next_contents_stream() {
    assert_eq!(
        defect_text(&["BT /F1 12 Tf 72 700 Td (Kept) Tj", "ET"], ""),
        ["Kept"]
    );
    assert_eq!(
        defect_text(&["q BT /F1 12 Tf 72 700 Td", "(Kept) Tj"], ""),
        ["Kept"]
    );
}

#[test]
fn a_save_or_text_object_open_at_the_end_of_a_form_is_closed_implicitly() {
    assert_eq!(
        defect_text(&["/Fm1 Do"], "q BT /F1 12 Tf 72 700 Td (Form text) Tj"),
        ["Form text"]
    );
}

#[test]
fn painting_a_name_missing_from_the_resources_draws_nothing() {
    let text = line(72, 700, "Kept");
    for content in [
        format!("/Nope Do {text}"),
        format!("q 100 0 0 100 72 500 cm /Nope Do Q {text}"),
        format!("q 1 0 0.5 1 0 0 cm /Nope Do Q {text}"),
        format!("{text} /Nope Do"),
    ] {
        assert_eq!(defect_text(&[&content], ""), ["Kept"], "{content}");
    }
    assert_eq!(
        defect_text(&["/Fm1 Do"], &format!("/Nope Do q /Nope Do Q {text}")),
        ["Kept"]
    );
}

#[test]
fn painting_a_listed_unsupported_name_is_still_refused() {
    let error = defect_result(&["/Bad Do"], "").expect_err("a listed PostScript XObject");
    assert_ne!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn the_graphics_state_depth_limit_holds_after_surplus_restores() {
    let ok = "q ".repeat(32);
    assert!(defect_result(&[&format!("{} {ok}", "Q ".repeat(40))], "").is_ok());
    let too_deep = "q ".repeat(33);
    for content in [too_deep.clone(), format!("{} {too_deep}", "Q ".repeat(40))] {
        let error = defect_result(&[&content], "").expect_err("33 nested saves");
        assert_eq!(error.code(), SafetyCode::LimitExceeded);
        assert_eq!(error.resource(), Some("graphics-state depth"));
    }
}

#[test]
fn a_truncated_operator_is_still_refused() {
    let error = defect_result(&["BT /F1 12 Tf 72 700 Td (Cut"], "").expect_err("open string");
    assert_eq!(error.code(), SafetyCode::Malformed);
}

#[test]
fn a_surplus_restore_keeps_the_current_transform() {
    let text = line(72, 700, "Moved off the page");
    let content = format!("1 0 0 1 0 -5000 cm Q {text}");
    assert!(defect_text(&[&content], "").is_empty());
}

#[test]
fn a_surplus_restore_leaves_the_text_spacing_untouched() {
    assert_spacing_end("5 Tc Q", "(Hello) Tj", "Hello", 52.336, 700.0);
}

const SET12: &str = "BT /F1 12 Tf ET";

const BIG: &str = "BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET";

const TAIL: &str = "BT 1 0 0 1 72 700 Tm (Hello) Tj 1 0 0 1 103.336 700 Tm (World) Tj ET";

#[test]
fn a_font_size_set_inside_a_save_does_not_outlive_the_restore() {
    let block = format!("{SET12} q {BIG} Q {TAIL}");
    assert_eq!(defect_text(&[&block], ""), ["Hello World", "Big"]);
    let smaller = format!("{SET12} q BT /F1 6 Tf ET Q {TAIL}");
    assert_eq!(defect_text(&[&smaller], ""), ["Hello World"]);
}

#[test]
fn a_font_size_set_inside_a_save_is_restored_across_contents_streams() {
    let first = format!("{SET12} q {BIG}");
    let second = format!("Q {TAIL}");
    assert_eq!(defect_text(&[&first, &second], ""), ["Hello World", "Big"]);
}

#[test]
fn a_font_size_set_inside_a_save_is_restored_inside_a_form() {
    let form = format!("{SET12} q {BIG} Q {TAIL}");
    assert_eq!(defect_text(&["/Fm1 Do"], &form), ["Hello World", "Big"]);
}

#[test]
fn nested_saves_restore_the_size_of_their_own_level() {
    let content = format!("{SET12} q BT /F1 30 Tf ET q {BIG} Q Q {TAIL}");
    assert_eq!(defect_text(&[&content], ""), ["Hello World", "Big"]);
    let middle = format!("{SET12} q BT /F1 30 Tf ET q BT /F1 18 Tf ET Q Q {TAIL}");
    assert_eq!(defect_text(&[&middle], ""), ["Hello World"]);
}

#[test]
fn a_size_set_before_a_save_returns_after_a_different_size_inside_it() {
    let tail = "BT 1 0 0 1 72 700 Tm (Hello) Tj 1 0 0 1 136.672 700 Tm (World) Tj ET";
    let content = format!("BT /F1 24 Tf ET q BT /F1 6 Tf ET Q {tail}");
    assert_eq!(defect_text(&[&content], ""), ["Hello World"]);
}

#[test]
fn a_surplus_restore_leaves_the_font_size_untouched() {
    for content in [
        format!("{SET12} Q Q {TAIL}"),
        format!("{SET12} q Q Q {TAIL}"),
        format!("{SET12} q {BIG} Q Q {TAIL}"),
    ] {
        assert_eq!(defect_text(&[&content], "")[0], "Hello World", "{content}");
    }
}

#[test]
fn a_surplus_restore_keeps_a_size_that_is_not_the_default() {
    let tail = "BT 1 0 0 1 72 700 Tm (Hello) Tj 1 0 0 1 136.672 700 Tm (World) Tj ET";
    let content = format!("BT /F1 24 Tf ET Q Q {tail}");
    assert_eq!(defect_text(&[&content], ""), ["Hello World"]);
}

#[test]
fn a_smaller_word_in_a_save_continues_the_line_at_the_restored_size() {
    let saved = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (x) Tj ET q BT /F1 8 Tf 1 0 0 1 79.3 701 Tm (2) Tj ET Q BT 1 0 0 1 84 700 Tm ( end) Tj ET";
    let explicit = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (x) Tj /F1 8 Tf 1 0 0 1 79.3 701 Tm (2) Tj /F1 12 Tf 1 0 0 1 84 700 Tm ( end) Tj ET";
    let expected = defect_text(&[explicit], "");
    assert_eq!(expected.len(), 1);
    assert_eq!(defect_text(&[saved], ""), expected);
}
