use iqleb_core::rich_content::{
    ModelValidationError, ObjectContent, Presentation, SlideElement, Spacing, TextBody,
    MAX_SPACING_PERCENT_THOUSANDTHS, MAX_TEXT_INSET_EMU,
};

use super::support::{
    deck_with_slide, named, paragraph_xml, paragraphs, read_parts, text_lines, text_shape,
};

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 400.0, 300.0);

fn gap(first: &str, second: &str) -> f32 {
    let paragraphs = paragraph_xml(first, "First") + &paragraph_xml(second, "Second");
    let deck = deck_with_slide("", &text_shape(10, FRAME, "", &paragraphs));
    let lines = text_lines(&read_parts(&deck));
    lines[1].1 - lines[0].1
}

fn edit(presentation: &mut Presentation, change: impl Fn(&mut TextBody)) {
    for element in &mut presentation.slides[0].elements {
        if let SlideElement::Object(object) = element {
            if let ObjectContent::Shape(shape) = &mut object.content {
                change(shape.text.as_mut().expect("text"));
            }
        }
    }
}

#[test]
fn space_after_pushes_the_next_paragraph_down() {
    let base = gap(">", ">");
    let spaced = gap(r#"><a:spcAft><a:spcPts val="1200"/></a:spcAft>"#, ">");
    assert!((spaced - base - 12.0).abs() < 0.05, "{base} {spaced}");
}

#[test]
fn space_before_pushes_the_paragraph_down() {
    let base = gap(">", ">");
    let spaced = gap(">", r#"><a:spcBef><a:spcPts val="2400"/></a:spcBef>"#);
    assert!((spaced - base - 24.0).abs() < 0.05, "{base} {spaced}");
}

#[test]
fn a_percentage_line_spacing_scales_the_line_height() {
    let properties = r#"><a:lnSpc><a:spcPct val="200000"/></a:lnSpc>"#;
    let spaced = gap(properties, properties);
    let base = gap(">", ">");
    assert!((spaced - 2.0 * base).abs() < 0.05, "{base} {spaced}");
}

#[test]
fn an_exact_line_spacing_sets_the_line_height_in_points() {
    let properties = r#"><a:lnSpc><a:spcPts val="4000"/></a:lnSpc>"#;
    let spaced = gap(properties, properties);
    assert!((spaced - 40.0).abs() < 0.05, "{spaced}");
}

#[test]
fn spacing_is_read_into_the_model_and_bounded() {
    let properties = r#"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPts val="99999999"/></a:spcBef><a:spcAft><a:spcPts val="-1"/></a:spcAft>"#;
    let deck = deck_with_slide(
        "",
        &text_shape(10, FRAME, "", &paragraph_xml(properties, "Only")),
    );
    let presentation = read_parts(&deck);
    let spacing = paragraphs(named(&presentation, 0, "Box 10"))[0].spacing;
    assert_eq!(
        spacing.line,
        Some(Spacing::Percent {
            thousandths: 90_000
        })
    );
    assert_eq!(
        spacing.before,
        Some(Spacing::Points {
            hundredths: iqleb_core::rich_content::MAX_SPACING_POINT_HUNDREDTHS
        })
    );
    assert_eq!(spacing.after, None);
}

#[test]
fn out_of_range_spacing_in_a_model_is_refused_before_rendering() {
    let deck = deck_with_slide("", &text_shape(10, FRAME, "", &paragraph_xml(">", "Only")));
    let mut presentation = read_parts(&deck);
    edit(&mut presentation, |body| {
        body.paragraphs[0].spacing.after = Some(Spacing::Points {
            hundredths: u32::MAX,
        });
    });
    assert!(matches!(
        presentation.validate(),
        Err(ModelValidationError::SpacingOutOfRange { slide: 0 })
    ));
}

#[test]
fn the_bounds_themselves_are_valid_and_an_out_of_range_inset_is_refused() {
    let deck = deck_with_slide("", &text_shape(10, FRAME, "", &paragraph_xml(">", "Only")));
    let mut presentation = read_parts(&deck);
    edit(&mut presentation, |body| {
        body.paragraphs[0].spacing.line = Some(Spacing::Percent {
            thousandths: MAX_SPACING_PERCENT_THOUSANDTHS,
        });
        body.insets.left_emu = Some(MAX_TEXT_INSET_EMU);
    });
    assert_eq!(presentation.validate(), Ok(()));
    edit(&mut presentation, |body| {
        body.insets.left_emu = Some(MAX_TEXT_INSET_EMU + 1)
    });
    assert_eq!(
        presentation.validate(),
        Err(ModelValidationError::InsetOutOfRange { slide: 0 })
    );
}
