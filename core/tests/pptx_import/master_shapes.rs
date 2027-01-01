use iqleb_core::rich_content::{ObjectContent, Presentation};

use super::support::*;

const MASTER: &str = "ppt/slideMasters/slideMaster1.xml";
const LAYOUT: &str = "ppt/slideLayouts/slideLayout1.xml";

fn label(id: u32, text: &str) -> String {
    text_shape(id, (20.0, 20.0, 200.0, 40.0), "", &paragraph_xml(">", text))
}

fn append(deck: &mut Parts, part: &str, shapes: &str) {
    let xml = text_of(deck, part).replacen("</p:spTree>", &format!("{shapes}</p:spTree>"), 1);
    set(deck, part, xml);
}

fn hide_master_shapes(deck: &mut Parts, part: &str, root: &str) {
    let xml = text_of(deck, part).replacen(
        &format!("<{root} "),
        &format!("<{root} showMasterSp=\"0\" "),
        1,
    );
    set(deck, part, xml);
}

fn decorated() -> Parts {
    let mut deck = deck_with_slide("", &label(2, "own"));
    append(&mut deck, MASTER, &label(2, "master"));
    append(&mut deck, LAYOUT, &label(2, "layout"));
    deck
}

fn texts(presentation: &Presentation, slide: usize) -> Vec<String> {
    objects(presentation, slide)
        .into_iter()
        .filter_map(|object| match &object.content {
            ObjectContent::Shape(shape) => shape.text.as_ref(),
            _ => None,
        })
        .flat_map(|body| body.paragraphs.iter().map(plain))
        .filter(|text| !text.is_empty())
        .collect()
}

#[test]
fn master_then_layout_shapes_lie_under_the_slide_shapes() {
    let presentation = read_parts(&decorated());
    assert_eq!(texts(&presentation, 0), ["master", "layout", "own"]);
    let ids: Vec<Option<u32>> = objects(&presentation, 0)
        .iter()
        .map(|object| object.id)
        .collect();
    assert_eq!(ids, [None, None, Some(2)]);
}

#[test]
fn shapes_in_a_master_group_carry_no_id() {
    let mut deck = deck_with_slide("", &label(2, "own"));
    let group = format!(
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"2\" name=\"g\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{}</p:grpSp>",
        label(3, "grouped")
    );
    append(&mut deck, MASTER, &group);
    let presentation = read_parts(&deck);
    let group = objects(&presentation, 0)[0];
    let ObjectContent::Group(children) = &group.content else {
        panic!("not a group: {group:?}")
    };
    assert_eq!((group.id, children[0].id), (None, None));
}

#[test]
fn a_slide_can_hide_the_inherited_shapes() {
    let mut deck = decorated();
    hide_master_shapes(&mut deck, SLIDE_PART, "p:sld");
    assert_eq!(texts(&read_parts(&deck), 0), ["own"]);
}

#[test]
fn a_layout_can_hide_the_master_shapes_only() {
    let mut deck = decorated();
    hide_master_shapes(&mut deck, LAYOUT, "p:sldLayout");
    assert_eq!(texts(&read_parts(&deck), 0), ["layout", "own"]);
}

#[test]
fn master_placeholders_are_not_drawn() {
    let mut deck = deck_with_slide("", &label(2, "own"));
    let footer = label(9, "footer prompt").replacen(
        "<p:nvPr/>",
        "<p:nvPr><p:ph type=\"ftr\" idx=\"3\"/></p:nvPr>",
        1,
    );
    append(&mut deck, MASTER, &footer);
    assert_eq!(texts(&read_parts(&deck), 0), ["own"]);
}

#[test]
fn a_master_slide_number_field_takes_the_number_of_each_slide() {
    let mut deck = decorated();
    let number = label(7, "stale").replacen(
        "<a:r><a:rPr lang=\"en-US\" sz=\"2000\"/><a:t>stale</a:t></a:r>",
        "<a:fld id=\"{1}\" type=\"slidenum\"><a:t>&#8249;#&#8250;</a:t></a:fld>",
        1,
    );
    append(&mut deck, MASTER, &number);
    let date = label(8, "kept").replacen(
        "<a:r><a:rPr lang=\"en-US\" sz=\"2000\"/><a:t>kept</a:t></a:r>",
        "<a:fld id=\"{2}\" type=\"datetime1\"><a:t>24 December</a:t></a:fld>",
        1,
    );
    append(&mut deck, MASTER, &date);
    let main = text_of(&deck, "ppt/presentation.xml").replacen(
        "<p:presentation ",
        "<p:presentation firstSlideNum=\"5\" ",
        1,
    );
    set(&mut deck, "ppt/presentation.xml", main);
    let presentation = read_parts(&deck);
    assert_eq!(
        texts(&presentation, 0),
        ["master", "5", "24 December", "layout", "own"]
    );
    assert!(texts(&presentation, 1).contains(&"6".to_owned()));
}

#[test]
fn hidden_shapes_of_the_master_and_layout_are_not_drawn() {
    let mut deck = decorated();
    let hidden =
        |id, text: &str| label(id, text).replacen("<p:cNvPr ", "<p:cNvPr hidden=\"1\" ", 1);
    let object = "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"9\" name=\"data\" hidden=\"1\"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x=\"1\" y=\"1\"/><a:ext cx=\"1\" cy=\"1\"/></p:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/presentationml/2006/ole\"/></a:graphic></p:graphicFrame>";
    append(
        &mut deck,
        MASTER,
        &format!("{}{object}", hidden(8, "secret")),
    );
    append(&mut deck, LAYOUT, &hidden(8, "layout secret"));
    let presentation = read_parts(&deck);
    assert_eq!(texts(&presentation, 0), ["master", "layout", "own"]);
    assert_eq!(objects(&presentation, 0).len(), 3);
}

#[test]
fn hidden_shapes_and_placeholders_in_master_groups_are_not_drawn() {
    let mut deck = deck_with_slide("", &label(2, "own"));
    let prompt = label(4, "prompt").replacen(
        "<p:nvPr/>",
        "<p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr>",
        1,
    );
    let secret = label(5, "secret").replacen("<p:cNvPr ", "<p:cNvPr hidden=\"1\" ", 1);
    let group = |hidden: &str, shapes: &str| {
        format!(
            "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"2\" name=\"g\" {hidden}/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{shapes}</p:grpSp>"
        )
    };
    let fallback = format!(
        "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Fallback>{secret}</mc:Fallback></mc:AlternateContent>"
    );
    let nested = group(
        "",
        &format!("{}{prompt}{secret}{fallback}", label(3, "kept")),
    );
    let hidden = group("hidden=\"1\"", &label(6, "in a hidden group"));
    append(&mut deck, MASTER, &format!("{nested}{hidden}{fallback}"));
    let presentation = read_parts(&deck);
    let inherited = objects(&presentation, 0);
    assert_eq!(inherited.len(), 2);
    let ObjectContent::Group(children) = &inherited[0].content else {
        panic!("not a group: {:?}", inherited[0])
    };
    assert_eq!(children.len(), 1);
}

#[test]
fn inherited_shapes_repeated_past_the_bound_are_left_out_and_noted() {
    let mut deck = decorated();
    let large = label(7, "large").replacen(
        "<p:cNvPr ",
        &format!("<p:cNvPr descr=\"{}\" ", "x".repeat(1 << 20)),
        1,
    );
    append(&mut deck, MASTER, &large);
    let main = text_of(&deck, "ppt/presentation.xml");
    let start = main.find("<p:sldId ").expect("slide list");
    let end = start + main[start..].find("/>").expect("slide entry") + 2;
    let repeated = main[start..end].repeat(70);
    set(
        &mut deck,
        "ppt/presentation.xml",
        format!("{}{repeated}{}", &main[..start], &main[end..]),
    );
    let presentation = read_parts(&deck);
    assert_eq!(
        texts(&presentation, 0),
        ["master", "large", "layout", "own"]
    );
    assert_eq!(texts(&presentation, 69), ["own"]);
    let report = scene_of(&presentation).report;
    let omitted = &report.downgrades["master and layout shapes"];
    assert_eq!(omitted.last(), Some(&73));
    assert!(!omitted.contains(&1));
}

#[test]
fn another_note_on_a_slide_does_not_report_master_shapes_as_left_out() {
    let mut deck = decorated();
    let slide = text_of(&deck, SLIDE_PART).replacen("</p:sld>", "<p:timing/></p:sld>", 1);
    set(&mut deck, SLIDE_PART, slide);
    let presentation = read_parts(&deck);
    assert!(!presentation.diagnostics.is_empty());
    let report = scene_of(&presentation).report;
    assert!(!report.downgrades.contains_key("master and layout shapes"));
}
