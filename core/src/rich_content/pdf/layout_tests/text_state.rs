use super::super::test_support::*;
use super::super::*;
use super::fixtures::*;

#[test]
fn the_displacement_of_a_piece_follows_the_text_state() {
    let tj = "(He llo) Tj";
    for (state, show, first, end, y) in [
        ("", tj, "He llo", 30.672, 700.0),
        ("2 Tc", tj, "He llo", 42.672, 700.0),
        ("10 Tw", tj, "He llo", 40.672, 700.0),
        ("10 Tw", "(Hello) Tj", "Hello", 27.336, 700.0),
        ("10 Tw", "(He!llo) Tj", "He!llo", 30.672, 700.0),
        ("50 Tz", tj, "He llo", 15.336, 700.0),
        ("2 Tc 10 Tw 50 Tz", tj, "He llo", 26.336, 700.0),
        ("1 Tc 200 Tz", tj, "He llo", 73.344, 700.0),
        ("-0.5 Tc", "(Hello) Tj", "Hello", 24.836, 700.0),
        ("-3 Tc", "(Hello) Tj", "Hello", 12.336, 700.0),
        ("-3 Tc 50 Tz", "(Hello) Tj", "Hello", 6.168, 700.0),
        (
            "1 Tc 50 Tz",
            "[(He ) -200 (llo)] TJ",
            "He llo",
            19.536,
            700.0,
        ),
        ("1 Tc 12 TL", "(He llo) '", "He llo", 36.672, 688.0),
        ("12 TL", "10 2 (He llo) \"", "He llo", 52.672, 688.0),
        ("12 TL", "10 2 () \" (He llo) Tj", "He llo", 52.672, 688.0),
        ("2 Tc q 7 Tc 9 Tw Q", tj, "He llo", 42.672, 700.0),
        ("q 2 Tc 9 Tw Q", tj, "He llo", 30.672, 700.0),
    ] {
        assert_spacing_end(state, show, first, end, y);
    }
}

#[test]
fn text_state_set_in_an_earlier_text_object_persists() {
    let content = "BT 2 Tc 10 Tw 50 Tz ET BT /F1 12 Tf 1 0 0 1 72 700 Tm (He llo) Tj 1 0 0 1 98.336 700 Tm (World) Tj ET";
    assert!(converts(&font_pdf(content, &[HELVETICA])).contains("\"He lloWorld\""));
}

#[test]
fn text_state_starts_afresh_in_a_form() {
    let page = "BT /F1 12 Tf 2 Tc 10 Tw 50 Tz ET /Fm1 Do";
    let form = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (Hello) Tj 1 0 0 1 99.336 700 Tm (World) Tj ET";
    let document = format!("{:?}", form_document(&one_form_pdf(page, "", form)));
    assert!(document.contains("\"HelloWorld\""), "{document}");
}

#[test]
fn a_single_run_with_character_spacing_stays_one_run() {
    let content = "BT /F1 12 Tf 2 Tc 72 700 Td (Spaced) Tj ET";
    assert!(converts(&font_pdf(content, &[HELVETICA])).contains("\"Spaced\""));
}

#[test]
fn invalid_horizontal_scaling_and_operands_follow_the_existing_refusals() {
    for content in [
        "BT /F1 12 Tf 0 Tz (a) Tj ET",
        "BT /F1 12 Tf -50 Tz (a) Tj ET",
    ] {
        assert!(refusal(&font_pdf(content, &[HELVETICA])).contains("horizontal scaling"));
    }
    for content in ["BT Tc ET", "BT (a) Tw ET", "BT Tz ET", "BT 1 (a) Tc ET"] {
        let error = parse_pdf(
            &font_pdf(content, &[HELVETICA]),
            &ProcessingLimits::default(),
            &WorkControl::default(),
        )
        .expect_err("malformed operands refuse");
        assert_eq!(error.code(), SafetyCode::Malformed, "{content}");
    }
}

const ISSUE_PAGES: [(&str, &str, &str); 4] = [
    (
        "BT /F1 12 Tf 2 Tc 1 0 0 1 72 700 Tm (Hel) Tj 1 0 0 1 96 700 Tm (lo) Tj ET",
        "\"Hello\"",
        "tc_pos",
    ),
    (
        "BT /F1 12 Tf -0.5 Tc 1 0 0 1 72 700 Tm (Hello) Tj 1 0 0 1 99.672 700 Tm (world) Tj ET",
        "\"Hello world\"",
        "tc_neg",
    ),
    (
        "BT /F1 12 Tf 50 Tz 1 0 0 1 72 700 Tm (Hel) Tj 1 0 0 1 81 700 Tm (lo) Tj ET",
        "\"Hello\"",
        "tz",
    ),
    (
        "BT /F1 12 Tf 10 Tw 1 0 0 1 72 700 Tm (a b ) Tj 1 0 0 1 112.016 700 Tm (cd) Tj ET",
        "\"a b cd\"",
        "tw",
    ),
];

#[test]
fn the_issue_pages_read_as_one_line() {
    for (content, expected, name) in ISSUE_PAGES {
        let text = converts(&font_pdf(content, &[HELVETICA]));
        assert!(text.contains(expected), "{name}\n{text}");
        assert_eq!(
            text.matches("Paragraph(Paragraph").count(),
            1,
            "{name}\n{text}"
        );
    }
}

#[test]
fn fpdf2_pages_with_character_spacing_and_stretching_read_as_one_line() {
    for (state, second_x) in [
        ("1.00 Tc", 66.85),
        ("-0.50 Tc", 59.35),
        ("150.00 Tz", 77.19),
        ("70.00 Tz", 52.65),
    ] {
        let content = format!(
            "BT {state} ET\nBT /F1 12.00 Tf ET\nBT 31.18 701.44 Td (Hello ) Tj ET\nBT /F2 12.00 Tf ET\nBT {second_x} 701.44 Td (world and more) Tj ET"
        );
        let text = converts(&font_pdf(&content, &[HELVETICA, HELVETICA_BOLD]));
        assert!(text.contains("\"Hello world and more\""), "{state}\n{text}");
    }
}

fn undefined_font_glyph_end(raw: &str) -> f64 {
    let control = WorkControl::default();
    let objects = BTreeMap::new();
    let budget = PdfBudget::new(ProcessingLimits::default().pdf, &control);
    let mut fonts = FontDecoder::new(None, &objects, budget, Rc::default());
    let advance = fonts.advance(Some("F9"), raw, &control).unwrap();
    advance.glyph_em / 1_000.0 * 12.0
}

#[test]
fn character_spacing_under_an_undefined_font_is_added_once_per_utf8_character() {
    let shown = "yé一€¿";
    let raw: String = shown.bytes().map(char::from).collect();
    let end = undefined_font_glyph_end(&raw) + 5.0 * 2.0;
    let page = |x: f64| {
        let content = format!(
            "BT /F9 12 Tf 2 Tc 1 0 0 1 72 700 Tm ({shown}) Tj 1 0 0 1 {x:.3} 700 Tm (World) Tj ET"
        );
        converts(&font_pdf(&content, &[]))
    };
    let joined = page(72.0 + end);
    assert!(joined.contains("\"yé一€¿World\""), "{joined}");
    let spaced = page(72.0 + end + 2.4);
    assert!(spaced.contains("\"yé一€¿ World\""), "{spaced}");
}
