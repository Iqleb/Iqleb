use iqleb_core::rich_content::{Presentation, TextAnchor, TextBody};

use super::support::{
    deck_with_slide, named, paragraph_xml, read_parts, set, text_body, text_lines, text_of,
    text_shape,
};

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 300.0, 200.0);

fn first_line(body: &str) -> (f32, f32) {
    let paragraphs = paragraph_xml(">", "Hello");
    let deck = deck_with_slide("", &text_shape(10, FRAME, body, &paragraphs));
    text_lines(&read_parts(&deck))[0]
}

#[test]
fn authored_insets_move_the_text_inside_the_shape() {
    let (default_x, default_y) = first_line("");
    assert!((default_x - 107.2).abs() < 0.01, "{default_x}");
    let (x, y) = first_line(r#"lIns="914400" tIns="635000""#);
    assert!((x - 172.0).abs() < 0.01, "{x}");
    assert!(
        (y - default_y - (50.0 - 3.6)).abs() < 0.01,
        "{y} {default_y}"
    );
}

#[test]
fn the_vertical_anchor_places_the_text_block() {
    let (_, top) = first_line("");
    let (_, middle) = first_line(r#"anchor="ctr""#);
    let (_, bottom) = first_line(r#"anchor="b""#);
    assert!(top < 50.0 + 30.0, "{top}");
    assert!((middle - (50.0 + 100.0)).abs() < 20.0, "{middle}");
    assert!((bottom - (50.0 + 200.0 - 3.6)).abs() < 8.0, "{bottom}");
}

#[test]
fn a_placeholder_inherits_the_anchor_of_its_master_placeholder() {
    let mut deck = deck_with_slide(
        "",
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr/><p:nvPr><p:ph type="ctrTitle"/></p:nvPr></p:nvSpPr><p:spPr></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>Quarterly</a:t></a:r></a:p></p:txBody></p:sp>"#,
    );
    let before = text_lines(&read_parts(&deck))[0].1;
    let master = text_of(&deck, "ppt/slideMasters/slideMaster1.xml").replacen(
        "<a:bodyPr/>",
        r#"<a:bodyPr anchor="b"/>"#,
        1,
    );
    set(&mut deck, "ppt/slideMasters/slideMaster1.xml", master);
    let after = text_lines(&read_parts(&deck))[0].1;
    assert!(after > before + 20.0, "{before} {after}");
}

fn body_of(presentation: &Presentation) -> TextBody {
    text_body(named(presentation, 0, "Box 10")).clone()
}

#[test]
fn insets_and_anchor_are_read_into_the_model_and_bounded() {
    let paragraphs = paragraph_xml(">", "Hello");
    let read = |body: &str| {
        body_of(&read_parts(&deck_with_slide(
            "",
            &text_shape(10, FRAME, body, &paragraphs),
        )))
    };
    let body = read(r#"lIns="1" tIns="2" rIns="3" bIns="4" anchor="ctr""#);
    assert_eq!(
        [
            body.insets.left_emu,
            body.insets.top_emu,
            body.insets.right_emu,
            body.insets.bottom_emu
        ],
        [Some(1), Some(2), Some(3), Some(4)]
    );
    assert_eq!(body.anchor, Some(TextAnchor::Middle));
    let body = read(r#"lIns="-5" tIns="999999999999" anchor="dist""#);
    assert_eq!(body.insets.left_emu, None);
    assert_eq!(
        body.insets.top_emu,
        Some(iqleb_core::rich_content::MAX_TEXT_INSET_EMU)
    );
    assert_eq!(body.anchor, None);
}

#[test]
fn an_explicit_zero_inset_is_kept() {
    let paragraphs = paragraph_xml(">", "Hello");
    let deck = deck_with_slide("", &text_shape(10, FRAME, r#"lIns="0""#, &paragraphs));
    assert_eq!(body_of(&read_parts(&deck)).insets.left_emu, Some(0));
}

#[test]
fn the_layout_placeholder_overrides_the_master_and_the_shape_overrides_both() {
    let title = |body: &str| {
        format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr/><p:nvPr><p:ph type="ctrTitle"/></p:nvPr></p:nvSpPr><p:spPr></p:spPr><p:txBody><a:bodyPr {body}/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>Quarterly</a:t></a:r></a:p></p:txBody></p:sp>"#
        )
    };
    let anchor_of = |own: &str| {
        let mut deck = deck_with_slide("", &title(own));
        for (part, anchor) in [
            ("ppt/slideMasters/slideMaster1.xml", "b"),
            ("ppt/slideLayouts/slideLayout1.xml", "ctr"),
        ] {
            let xml = text_of(&deck, part).replacen(
                "<a:bodyPr/>",
                &format!(r#"<a:bodyPr anchor="{anchor}"/>"#),
                1,
            );
            set(&mut deck, part, xml);
        }
        let presentation = read_parts(&deck);
        text_body(named(&presentation, 0, "Title 1")).anchor
    };
    assert_eq!(anchor_of(""), Some(TextAnchor::Middle));
    assert_eq!(anchor_of(r#"anchor="t""#), Some(TextAnchor::Top));
}
