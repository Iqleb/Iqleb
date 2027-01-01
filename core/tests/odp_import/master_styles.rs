use super::support::*;
use iqleb_core::rich_content::{ObjectContent, RgbColor, ShapeFill};

const RED: RgbColor = RgbColor {
    red: 255,
    green: 0,
    blue: 0,
};
const BLUE: RgbColor = RgbColor {
    red: 0,
    green: 0,
    blue: 255,
};

const NAMED: &str = "<style:style style:name=\"prMaster\" style:family=\"presentation\"><style:graphic-properties draw:fill=\"solid\" draw:fill-color=\"#ff0000\"/></style:style>\
<style:style style:name=\"prOwn\" style:family=\"presentation\"><style:graphic-properties draw:fill=\"solid\" draw:fill-color=\"#0000ff\"/></style:style>";

const MASTER_WITH_TITLE: &str = "<style:master-page style:name=\"Default\" style:page-layout-name=\"PM1\"><draw:frame presentation:style-name=\"prMaster\" presentation:class=\"title\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"2cm\"><draw:text-box><text:p>master</text:p></draw:text-box></draw:frame></style:master-page>";

fn frame(attributes: &str) -> String {
    format!("<draw:frame {attributes} svg:x=\"2cm\" svg:y=\"2cm\" svg:width=\"6cm\" svg:height=\"1cm\"><draw:text-box><text:p>slide</text:p></draw:text-box></draw:frame>")
}

fn fill_of(slide: &str) -> ShapeFill {
    let deck = Odp::slides(&page("A", slide))
        .with_styles(styles(NAMED, "", MASTER_WITH_TITLE))
        .read()
        .expect("read odp");
    match &objects(&deck, 0)[0].content {
        ObjectContent::Shape(shape) => shape.fill.clone(),
        other => panic!("not a shape: {other:?}"),
    }
}

#[test]
fn a_placeholder_inherits_the_master_placeholder_presentation_style() {
    assert_eq!(
        fill_of(&frame("presentation:class=\"title\"")),
        ShapeFill::Solid(RED)
    );
}

#[test]
fn an_own_presentation_style_overrides_the_master_one() {
    assert_eq!(
        fill_of(&frame(
            "presentation:class=\"title\" presentation:style-name=\"prOwn\""
        )),
        ShapeFill::Solid(BLUE)
    );
}

#[test]
fn a_shape_without_a_class_or_with_another_class_inherits_nothing() {
    assert_eq!(fill_of(&frame("")), ShapeFill::None);
    assert_eq!(
        fill_of(&frame("presentation:class=\"subtitle\"")),
        ShapeFill::None
    );
}
