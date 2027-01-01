use iqleb_core::rich_content::{ObjectContent, SlideParagraph};

use super::support::{deck_with_slide, named, paragraph_xml, read_parts, text_shape};

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 400.0, 300.0);
const NUMBERED: &str = r#"><a:buAutoNum type="arabicPeriod"/>"#;

fn markers(paragraphs: &str) -> Vec<Option<String>> {
    let deck = deck_with_slide("", &text_shape(10, FRAME, "", paragraphs));
    let presentation = read_parts(&deck);
    let ObjectContent::Shape(shape) = &named(&presentation, 0, "Box 10").content else {
        panic!("not a shape");
    };
    shape
        .text
        .as_ref()
        .expect("text")
        .paragraphs
        .iter()
        .map(|paragraph: &SlideParagraph| {
            let list = paragraph.paragraph.list.as_ref();
            list.map(|item| item.marker.clone())
        })
        .collect()
}

#[test]
fn a_paragraph_with_no_text_has_no_marker_and_takes_no_number() {
    let without_runs = r#"<a:p><a:pPr><a:buAutoNum type="arabicPeriod"/></a:pPr><a:endParaRPr lang="en-US"/></a:p>"#;
    let paragraphs = [
        paragraph_xml(NUMBERED, "Step one"),
        without_runs.to_owned(),
        paragraph_xml(NUMBERED, "Step two"),
        paragraph_xml(NUMBERED, ""),
        paragraph_xml(NUMBERED, " "),
    ]
    .concat();
    let numbered = |marker: &str| Some(marker.to_owned());
    assert_eq!(
        markers(&paragraphs),
        [numbered("1."), None, numbered("2."), None, numbered("3.")]
    );
}

#[test]
fn an_empty_unbulleted_paragraph_keeps_the_count_and_a_break_takes_a_number() {
    let break_only = r#"<a:p><a:pPr><a:buAutoNum type="arabicPeriod"/></a:pPr><a:br/></a:p>"#;
    let paragraphs = [
        paragraph_xml(NUMBERED, "Step one"),
        r#"<a:p><a:pPr><a:buNone/></a:pPr></a:p>"#.to_owned(),
        paragraph_xml(NUMBERED, "Step two"),
        break_only.to_owned(),
    ]
    .concat();
    let numbered = |marker: &str| Some(marker.to_owned());
    assert_eq!(
        markers(&paragraphs),
        [numbered("1."), None, numbered("2."), numbered("3.")]
    );
}
