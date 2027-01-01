use iqleb_core::rich_content::{Bullet, ObjectContent, Presentation};

use super::support::{deck_with_slide, named, read_parts, scene_of, text_shape};

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 400.0, 300.0);

fn paragraph(font: &str, marker: &str) -> String {
    format!(
        r#"<a:p><a:pPr>{font}<a:buChar char="{marker}"/></a:pPr><a:r><a:t>item</a:t></a:r></a:p>"#
    )
}

fn deck(paragraphs: &str) -> Presentation {
    read_parts(&deck_with_slide("", &text_shape(10, FRAME, "", paragraphs)))
}

fn font(typeface: &str) -> String {
    format!(r#"<a:buFont typeface="{typeface}"/>"#)
}

fn markers(presentation: &Presentation) -> Vec<String> {
    let ObjectContent::Shape(shape) = &named(presentation, 0, "Box 10").content else {
        panic!("not a shape");
    };
    let text = shape.text.as_ref().expect("text");
    text.paragraphs
        .iter()
        .map(|paragraph| match &paragraph.bullet {
            Bullet::Character(marker) => marker.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_symbol_font_bullet_is_read_as_the_character_the_font_shows() {
    let paragraphs = [
        paragraph(&font("Wingdings"), "\u{a7}"),
        paragraph(&font("wingdings"), "\u{f0fc}"),
        paragraph(&font("Symbol"), "\u{b7}"),
        paragraph(&font("Arial"), "\u{a7}"),
        paragraph("", "\u{a7}"),
        paragraph(&font("Wingdings"), "\u{2022}"),
    ]
    .concat();
    assert_eq!(
        markers(&deck(&paragraphs)),
        ["\u{25aa}", "\u{2713}", "\u{2022}", "\u{a7}", "\u{a7}", "\u{2022}"]
    );
}

#[test]
fn a_font_without_a_table_leaves_a_private_use_character() {
    let paragraphs = [
        paragraph(&font("Wingdings 2"), "P"),
        paragraph(&font("Wingdings 3"), "\u{f075}"),
        paragraph(&font("Webdings"), "4"),
    ]
    .concat();
    assert_eq!(
        markers(&deck(&paragraphs)),
        ["\u{f050}", "\u{f075}", "\u{f034}"]
    );
}

#[test]
fn a_bullet_font_is_inherited_and_the_text_font_choice_clears_it() {
    let paragraphs = format!(
        r#"<a:lstStyle><a:lvl1pPr><a:buFont typeface="Wingdings"/></a:lvl1pPr></a:lstStyle>{}{}"#,
        paragraph("", "\u{a7}"),
        paragraph("<a:buFontTx/>", "\u{a7}")
    );
    let shape = text_shape(10, FRAME, "", &paragraphs).replacen("<a:lstStyle/>", "", 1);
    let presentation = read_parts(&deck_with_slide("", &shape));
    assert_eq!(markers(&presentation), ["\u{25aa}", "\u{a7}"]);
}

#[test]
fn a_marker_with_no_glyph_is_reported_missing() {
    let presentation = deck(&paragraph("", "\u{f0fc}"));
    let missing = scene_of(&presentation).report.missing_glyphs;
    assert_eq!(missing.first, [('\u{f0fc}', 1)]);
}

#[test]
fn a_blank_bullet_in_a_font_without_a_table_stays_blank() {
    let paragraphs = [
        paragraph(&font("Wingdings 2"), " "),
        paragraph(&font("Webdings"), "\u{f020}"),
    ]
    .concat();
    assert_eq!(markers(&deck(&paragraphs)), [" ", " "]);
}
