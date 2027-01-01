use iqleb_core::rich_content::RgbColor;
use iqleb_core::slide_render::Op;

use super::support::{deck_with_slide, read_parts, scene_of, set, text_of};

const NAVY: RgbColor = RgbColor {
    red: 0x11,
    green: 0x22,
    blue: 0x33,
};

fn solid(color: &str) -> String {
    format!(
        r#"<p:bg><p:bgPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>"#
    )
}

fn page_fill(presentation: &iqleb_core::rich_content::Presentation) -> Option<RgbColor> {
    let scene = scene_of(presentation);
    match scene.pages[0].ops.first() {
        Some(Op::Path(path)) if path.stroke.is_none() => path.fill,
        _ => None,
    }
}

#[test]
fn a_slide_background_fills_the_page_behind_everything() {
    let deck = deck_with_slide(&solid("112233"), "");
    assert_eq!(page_fill(&read_parts(&deck)), Some(NAVY));
}

#[test]
fn a_slide_without_a_background_takes_its_masters() {
    let mut deck = deck_with_slide("", "");
    let master = text_of(&deck, "ppt/slideMasters/slideMaster1.xml").replacen(
        r#"<p:cSld name="Office Theme">"#,
        &format!(r#"<p:cSld name="Office Theme">{}"#, solid("112233")),
        1,
    );
    set(&mut deck, "ppt/slideMasters/slideMaster1.xml", master);
    assert_eq!(page_fill(&read_parts(&deck)), Some(NAVY));
}

#[test]
fn a_background_reference_resolves_through_the_theme() {
    let background = r#"<p:bg><p:bgRef idx="1001"><a:srgbClr val="112233"/></p:bgRef></p:bg>"#;
    let deck = deck_with_slide(background, "");
    assert_eq!(page_fill(&read_parts(&deck)), Some(NAVY));
}
