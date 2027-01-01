use iqleb_core::rich_content::RgbColor;

use super::support::*;

const RED: RgbColor = RgbColor {
    red: 255,
    green: 0,
    blue: 0,
};
const GREEN: RgbColor = RgbColor {
    red: 0,
    green: 255,
    blue: 0,
};

fn colours(list_style: &str, run: &str) -> Vec<Option<RgbColor>> {
    let shape = format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="styled"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></a:xfrm></p:spPr><p:style><a:lnRef idx="0"><a:srgbClr val="000000"/></a:lnRef><a:fillRef idx="0"><a:srgbClr val="000000"/></a:fillRef><a:effectRef idx="0"><a:srgbClr val="000000"/></a:effectRef><a:fontRef idx="minor"><a:srgbClr val="FF0000"/></a:fontRef></p:style><p:txBody><a:bodyPr/><a:lstStyle>{list_style}</a:lstStyle><a:p><a:r><a:rPr lang="en-US">{run}</a:rPr><a:t>one</a:t></a:r></a:p><a:p><a:pPr lvl="4"/><a:r><a:t>five</a:t></a:r></a:p></p:txBody></p:sp>"#
    );
    paragraphs(named(
        &read_parts(&deck_with_slide("", &shape)),
        0,
        "styled",
    ))
    .iter()
    .map(|paragraph| paragraph.paragraph.runs[0].style.color)
    .collect()
}

#[test]
fn the_style_font_colour_is_the_default_of_the_shape_text() {
    assert_eq!(colours("", ""), [Some(RED), Some(RED)]);
}

#[test]
fn list_and_run_colours_of_the_shape_win_over_the_style() {
    let green = r#"<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>"#;
    let list = format!("<a:lvl1pPr><a:defRPr>{green}</a:defRPr></a:lvl1pPr>");
    assert_eq!(colours(&list, ""), [Some(GREEN), Some(RED)]);
    assert_eq!(colours("", green), [Some(GREEN), Some(RED)]);
}

fn styled_colour(geometry: &str, fill: &str) -> Option<RgbColor> {
    let shape = format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="styled"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></a:xfrm>{geometry}{fill}</p:spPr><p:style><a:fontRef idx="minor"><a:srgbClr val="FF0000"/></a:fontRef></p:style><p:txBody><a:bodyPr/><a:p><a:r><a:t>one</a:t></a:r></a:p></p:txBody></p:sp>"#
    );
    let deck = deck_with_slide("", &shape);
    paragraphs(named(&read_parts(&deck), 0, "styled"))[0]
        .paragraph
        .runs[0]
        .style
        .color
}

#[test]
fn an_authored_empty_fill_keeps_the_style_colour() {
    assert_eq!(styled_colour("", "<a:noFill/>"), Some(RED));
}

#[test]
fn a_fill_that_is_not_drawn_leaves_the_text_colour_alone() {
    let plain = styled_colour("", "<a:grpFill/>");
    assert_ne!(plain, Some(RED));
    assert_eq!(styled_colour("", r#"<a:pattFill prst="pct50"/>"#), plain);
    let unread = r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:scrgbClr r="0" g="0" b="100000"/></a:gs></a:gsLst></a:gradFill>"#;
    assert_eq!(styled_colour("", unread), plain);
}

#[test]
fn a_geometry_that_is_not_drawn_leaves_the_text_colour_alone() {
    let preset = r#"<a:prstGeom prst="flowChartProcess"><a:avLst/></a:prstGeom>"#;
    assert_ne!(styled_colour(preset, ""), Some(RED));
}

#[test]
fn the_style_colour_wins_over_the_master_other_style() {
    let mut deck = deck_with_slide(
        "",
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="styled"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/><p:style><a:fontRef idx="minor"><a:srgbClr val="FF0000"/></a:fontRef></p:style><p:txBody><a:bodyPr/><a:p><a:r><a:t>one</a:t></a:r></a:p></p:txBody></p:sp>"#,
    );
    let part = "ppt/slideMasters/slideMaster1.xml";
    let master = text_of(&deck, part);
    let start = master.find("<p:otherStyle>").expect("other style");
    let end = master.find("</p:otherStyle>").expect("other style end");
    let master = format!(
        r#"{}<p:otherStyle><a:lvl1pPr><a:defRPr><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></a:defRPr></a:lvl1pPr>{}"#,
        &master[..start],
        &master[end..]
    );
    set(&mut deck, part, master);
    let presentation = read_parts(&deck);
    let styled = named(&presentation, 0, "styled");
    assert_eq!(
        paragraphs(styled)[0].paragraph.runs[0].style.color,
        Some(RED)
    );
}
