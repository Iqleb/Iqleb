use super::support::*;
use iqleb_core::rich_content::{Bullet, ParagraphAlignment, Spacing, TabAlignment, TextDirection};

fn one_box(automatic: &str, paragraphs: &str) -> iqleb_core::rich_content::Presentation {
    read_with(
        automatic,
        &page("A", &text_box("1cm", "1cm", "10cm", "4cm", paragraphs)),
    )
}

#[test]
fn text_box_geometry_and_runs() {
    let deck = one_box("", "<text:p>Hello <text:span>world</text:span></text:p>");
    let object = objects(&deck, 0)[0];
    let bounds = object.frame.bounds.unwrap();
    assert_eq!(
        (
            bounds.x_emu,
            bounds.y_emu,
            bounds.width_emu,
            bounds.height_emu
        ),
        (360_000, 360_000, 3_600_000, 1_440_000)
    );
    let paragraphs = shape_text(object);
    assert_eq!(text_of(paragraphs[0]), "Hello world");
    assert_eq!(paragraphs[0].paragraph.runs.len(), 2);
}

#[test]
fn automatic_named_and_parent_styles_resolve_into_runs() {
    let automatic = "<style:style style:name=\"T1\" style:family=\"text\" style:parent-style-name=\"Base\"><style:text-properties fo:font-style=\"italic\" fo:color=\"#ff0000\"/></style:style>\
<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Sized\"><style:text-properties fo:font-weight=\"bold\"/></style:style>";
    let deck = {
        let styles = super::support::styles(
            "<style:style style:name=\"Base\" style:family=\"text\"><style:text-properties style:text-underline-style=\"solid\" style:text-line-through-style=\"solid\" fo:font-family=\"Arial\"/></style:style>\
<style:style style:name=\"Sized\" style:family=\"paragraph\"><style:text-properties fo:font-size=\"20pt\"/></style:style>",
            "",
            MASTER,
        );
        Odp::new(
            automatic,
            &page(
                "A",
                &text_box(
                    "0cm",
                    "0cm",
                    "5cm",
                    "2cm",
                    "<text:p text:style-name=\"P1\"><text:span text:style-name=\"T1\">styled</text:span></text:p>",
                ),
            ),
        )
        .with_styles(styles)
        .read()
        .unwrap()
    };
    let run = &shape_text(objects(&deck, 0)[0])[0].paragraph.runs[0];
    assert!(run.style.bold && run.style.italic && run.style.underline && run.style.strikethrough);
    assert_eq!(run.style.font_family.as_deref(), Some("Arial"));
    assert_eq!(run.style.font_size_half_points, Some(40));
    let color = run.style.color.unwrap();
    assert_eq!((color.red, color.green, color.blue), (255, 0, 0));
}

#[test]
fn whitespace_collapses_and_markers_expand() {
    let deck = one_box(
        "",
        "<text:p>  a   b<text:s text:c=\"2\"/>c<text:tab/>d<text:line-break/>e</text:p>",
    );
    assert_eq!(text_of(shape_text(objects(&deck, 0)[0])[0]), "a b  c\td\ne");
}

#[test]
fn right_to_left_paragraphs_and_alignment() {
    let automatic = "<style:style style:name=\"P1\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"left\" style:writing-mode=\"rl-tb\"/></style:style>\
<style:style style:name=\"P2\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"center\"/></style:style>";
    let deck = one_box(
        automatic,
        "<text:p text:style-name=\"P1\">مرحبا بالعالم</text:p><text:p text:style-name=\"P2\">mid</text:p>",
    );
    let paragraphs = shape_text(objects(&deck, 0)[0]);
    assert_eq!(
        paragraphs[0].paragraph.style.direction,
        TextDirection::RightToLeft
    );
    assert_eq!(
        paragraphs[0].paragraph.style.alignment,
        ParagraphAlignment::End
    );
    assert_eq!(text_of(paragraphs[0]), "مرحبا بالعالم");
    assert_eq!(
        paragraphs[1].paragraph.style.alignment,
        ParagraphAlignment::Center
    );
}

#[test]
fn bullets_numbers_and_nesting_levels() {
    let automatic = "<text:list-style style:name=\"L1\"><text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"•\"/><text:list-level-style-number text:level=\"2\" style:num-suffix=\".\" style:num-format=\"1\"/></text:list-style>";
    let deck = one_box(
        automatic,
        "<text:list text:style-name=\"L1\"><text:list-item><text:p>one</text:p><text:list><text:list-item><text:p>x</text:p></text:list-item><text:list-item><text:p>y</text:p></text:list-item></text:list></text:list-item></text:list><text:p>plain</text:p>",
    );
    let paragraphs = shape_text(objects(&deck, 0)[0]);
    assert_eq!(paragraphs[0].bullet, Bullet::Character("•".to_owned()));
    assert_eq!(paragraphs[0].level, 0);
    assert_eq!(paragraphs[1].level, 1);
    assert!(matches!(
        &paragraphs[1].bullet,
        Bullet::AutoNumber { start_at: 1, .. }
    ));
    assert_eq!(
        paragraphs[2].paragraph.list.as_ref().unwrap().number,
        Some(2)
    );
    assert_eq!(paragraphs[3].bullet, Bullet::None);
}

#[test]
fn spacing_indents_tabs_and_baseline() {
    let automatic = "<style:style style:name=\"P1\" style:family=\"paragraph\"><style:paragraph-properties fo:margin-left=\"1cm\" fo:text-indent=\"-0.5cm\" fo:margin-top=\"6pt\" fo:line-height=\"150%\"><style:tab-stops><style:tab-stop style:position=\"2cm\" style:type=\"right\"/></style:tab-stops></style:paragraph-properties></style:style>\
<style:style style:name=\"T1\" style:family=\"text\"><style:text-properties style:text-position=\"super 58%\"/></style:style>";
    let deck = one_box(
        automatic,
        "<text:p text:style-name=\"P1\">a<text:span text:style-name=\"T1\">2</text:span></text:p>",
    );
    let paragraph = shape_text(objects(&deck, 0)[0])[0];
    assert_eq!(paragraph.margin_left_emu, Some(360_000));
    assert_eq!(paragraph.indent_emu, Some(-180_000));
    assert_eq!(
        paragraph.spacing.before,
        Some(Spacing::Points { hundredths: 600 })
    );
    assert_eq!(
        paragraph.spacing.line,
        Some(Spacing::Percent {
            thousandths: 150_000
        })
    );
    assert_eq!(paragraph.tab_stops[0].alignment, TabAlignment::Right);
    assert_eq!(paragraph.tab_stops[0].position_emu, 720_000);
    assert!(paragraph.run_details[1].baseline_thousandths > 0);
}

#[test]
fn web_links_are_kept_and_script_links_are_dropped() {
    let deck = one_box(
        "",
        "<text:p><text:a xlink:href=\"https://example.org/\">site</text:a><text:a xlink:href=\"javascript:alert(1)\">bad</text:a></text:p>",
    );
    let runs = &shape_text(objects(&deck, 0)[0])[0].paragraph.runs;
    assert_eq!(
        runs[0].link.as_ref().unwrap().target,
        "https://example.org/"
    );
    assert!(runs[1].link.is_none());
}

#[test]
fn footer_and_slide_number_fields_resolve() {
    let slide = "<draw:page draw:name=\"A\" draw:master-page-name=\"Default\" presentation:use-footer-name=\"ftr1\">\
<draw:frame presentation:class=\"footer\" svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"4cm\" svg:height=\"1cm\"><draw:text-box><text:p><presentation:footer/></text:p></draw:text-box></draw:frame>\
<draw:frame presentation:class=\"page-number\" svg:x=\"5cm\" svg:y=\"0cm\" svg:width=\"4cm\" svg:height=\"1cm\"><draw:text-box><text:p><text:page-number>&lt;number&gt;</text:page-number></text:p></draw:text-box></draw:frame></draw:page>";
    let mut odp = Odp::slides(slide);
    odp.content = odp.content.replace(
        "<office:presentation>",
        "<office:presentation><presentation:footer-decl presentation:name=\"ftr1\">Confidential</presentation:footer-decl>",
    );
    let deck = odp.read().unwrap();
    let boxes = objects(&deck, 0);
    assert_eq!(text_of(shape_text(boxes[0])[0]), "Confidential");
    assert_eq!(text_of(shape_text(boxes[1])[0]), "1");
}

#[test]
fn right_alignment_on_a_left_to_right_paragraph_is_end_alignment() {
    let automatic = "<style:style style:name=\"P1\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"right\"/></style:style>";
    let deck = one_box(automatic, "<text:p text:style-name=\"P1\">x</text:p>");
    let paragraph = shape_text(objects(&deck, 0)[0])[0];
    assert_eq!(paragraph.paragraph.style.alignment, ParagraphAlignment::End);
}

#[test]
fn a_list_header_has_no_marker_and_does_not_consume_a_number() {
    let automatic = "<text:list-style style:name=\"L1\"><text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"1\"/></text:list-style>";
    let deck = one_box(
        automatic,
        "<text:list text:style-name=\"L1\"><text:list-header><text:p>Heading</text:p></text:list-header><text:list-item><text:p>one</text:p></text:list-item><text:list-item><text:p>two</text:p></text:list-item></text:list>",
    );
    let paragraphs = shape_text(objects(&deck, 0)[0]);
    assert_eq!(text_of(paragraphs[0]), "Heading");
    assert!(paragraphs[0].paragraph.list.is_none());
    assert_eq!(paragraphs[0].bullet, Bullet::None);
    assert_eq!(
        paragraphs[1].paragraph.list.as_ref().unwrap().number,
        Some(1)
    );
    assert_eq!(
        paragraphs[2].paragraph.list.as_ref().unwrap().number,
        Some(2)
    );
    deck.validate().unwrap();
}

#[test]
fn a_font_face_declared_only_in_content_xml_resolves_for_styles_xml_styles() {
    let named = "<style:style style:name=\"Base\" style:family=\"paragraph\"><style:text-properties style:font-name=\"Fancy\"/></style:style>";
    let mut odp = Odp::slides(&page(
        "A",
        &text_box(
            "0cm",
            "0cm",
            "5cm",
            "2cm",
            "<text:p text:style-name=\"Base\">styled</text:p>",
        ),
    ))
    .with_styles(super::support::styles(named, "", MASTER));
    odp.content = odp.content.replace(
        "<office:automatic-styles>",
        "<office:font-face-decls><style:font-face style:name=\"Fancy\" svg:font-family=\"'Fancy Sans'\"/></office:font-face-decls><office:automatic-styles>",
    );
    let deck = odp.read().unwrap();
    let run = &shape_text(objects(&deck, 0)[0])[0].paragraph.runs[0];
    assert_eq!(run.style.font_family.as_deref(), Some("Fancy Sans"));
}

#[test]
fn header_and_footer_fields_take_their_own_declaration() {
    let field = |name: &str| {
        text_box(
            "0cm",
            "0cm",
            "4cm",
            "1cm",
            &format!("<text:p><presentation:{name}/></text:p>"),
        )
    };
    let shapes = field("header") + &field("footer");
    let declared = "<presentation:header-decl presentation:name=\"hdr1\">HEAD</presentation:header-decl><presentation:footer-decl presentation:name=\"ftr1\">FOOT</presentation:footer-decl>";
    for (names, expected) in [
        (
            "presentation:use-header-name=\"hdr1\" presentation:use-footer-name=\"ftr1\"",
            ["HEAD", "FOOT"],
        ),
        ("presentation:use-footer-name=\"ftr1\"", ["", "FOOT"]),
    ] {
        let slide = page("A", &shapes).replacen("<draw:page ", &format!("<draw:page {names} "), 1);
        let deck = read_pages(&format!("{declared}{slide}"));
        let found: Vec<String> = objects(&deck, 0)
            .into_iter()
            .map(|object| shape_text(object).into_iter().map(text_of).collect())
            .collect();
        assert_eq!(found, expected, "{names}");
    }
}
