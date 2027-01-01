use super::support::*;
use iqleb_core::rich_content::{
    DocumentBlock, HeadingLevel, ParagraphAlignment, RgbColor, TextDirection,
};

const STYLES: &str = "<style:style style:name=\"Strong\" style:family=\"text\"><style:text-properties fo:font-weight=\"bold\"/></style:style>\
<style:style style:name=\"Emph\" style:family=\"text\"><style:text-properties fo:font-style=\"italic\" style:text-underline-style=\"solid\" style:text-line-through-style=\"solid\" fo:color=\"#ff8000\" fo:font-size=\"14pt\" fo:font-family=\"'Liberation Serif'\"/></style:style>\
<style:style style:name=\"Centered\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"center\"/></style:style>\
<style:style style:name=\"Right\" style:family=\"paragraph\"><style:paragraph-properties style:writing-mode=\"rl-tb\" fo:text-align=\"end\"/></style:style>\
<style:style style:name=\"Broken\" style:family=\"paragraph\"><style:paragraph-properties fo:break-before=\"page\"/></style:style>";

#[test]
fn headings_and_paragraphs_keep_their_order_and_levels() {
    let document = read_body(
        "<text:h text:outline-level=\"1\">Title</text:h><text:p>First</text:p><text:h text:outline-level=\"2\">Sub</text:h><text:p>Second</text:p>",
    );
    let paragraphs = paragraphs(&document);
    assert_eq!(
        paragraph_texts(&document),
        ["Title", "First", "Sub", "Second"]
    );
    assert_eq!(paragraphs[0].style.heading, Some(HeadingLevel::Level1));
    assert_eq!(paragraphs[1].style.heading, None);
    assert_eq!(paragraphs[2].style.heading, Some(HeadingLevel::Level2));
    assert!(document.diagnostics.is_empty());
}

#[test]
fn a_heading_deeper_than_six_is_written_as_level_six_and_reported() {
    let document = read_body("<text:h text:outline-level=\"8\">Deep</text:h>");
    assert_eq!(
        paragraphs(&document)[0].style.heading,
        Some(HeadingLevel::Level6)
    );
    assert_eq!(diagnostic_constructs(&document), ["heading level"]);
}

#[test]
fn a_heading_of_exactly_level_seven_is_reported_and_level_six_is_not() {
    let seven = read_body("<text:h text:outline-level=\"7\">Deep</text:h>");
    assert_eq!(diagnostic_constructs(&seven), ["heading level"]);
    let six = read_body("<text:h text:outline-level=\"6\">Edge</text:h>");
    assert!(diagnostic_constructs(&six).is_empty());
}

#[test]
fn only_custom_paragraph_styles_on_non_headings_keep_their_name() {
    let mut package = Package::body(
        "",
        "<text:p text:style-name=\"Standard\">a</text:p><text:p text:style-name=\"Quote\">b</text:p><text:h text:style-name=\"Custom_20_Head\" text:outline-level=\"1\">c</text:h>",
    );
    package.styles = Some(styles(
        "<style:style style:name=\"Standard\" style:family=\"paragraph\"/><style:style style:name=\"Quote\" style:family=\"paragraph\"/><style:style style:name=\"Custom_20_Head\" style:family=\"paragraph\"/>",
        "",
    ));
    let document = package.read().expect("read");
    let names: Vec<Option<&str>> = paragraphs(&document)
        .iter()
        .map(|paragraph| paragraph.style.name.as_deref())
        .collect();
    assert_eq!(names, [None, Some("Quote"), None]);
}

#[test]
fn inline_styles_resolve_through_automatic_styles() {
    let document = read_with(
        STYLES,
        "<text:p>plain <text:span text:style-name=\"Strong\">bold</text:span> <text:span text:style-name=\"Emph\">fancy</text:span></text:p>",
    );
    let runs = &paragraphs(&document)[0].runs;
    assert_eq!(runs.len(), 4);
    assert!(!runs[0].style.bold);
    assert!(runs[1].style.bold && !runs[1].style.italic);
    let fancy = &runs[3].style;
    assert!(fancy.italic && fancy.underline && fancy.strikethrough);
    assert_eq!(fancy.font_size_half_points, Some(28));
    assert_eq!(fancy.font_family.as_deref(), Some("Liberation Serif"));
    assert_eq!(
        fancy.color,
        Some(RgbColor {
            red: 0xff,
            green: 0x80,
            blue: 0
        })
    );
}

#[test]
fn paragraph_alignment_and_direction_come_from_the_paragraph_style() {
    let document = read_with(
        STYLES,
        "<text:p text:style-name=\"Centered\">mid</text:p><text:p text:style-name=\"Right\">end</text:p>",
    );
    let paragraphs = paragraphs(&document);
    assert_eq!(paragraphs[0].style.alignment, ParagraphAlignment::Center);
    assert_eq!(paragraphs[1].style.alignment, ParagraphAlignment::End);
    assert_eq!(paragraphs[1].style.direction, TextDirection::RightToLeft);
}

#[test]
fn whitespace_follows_the_opendocument_collapsing_rules() {
    let document = read_body(
        "<text:p>\n   leading   and\n  inner   </text:p><text:p>a<text:s text:c=\"3\"/>b<text:tab/>c<text:line-break/>d</text:p><text:p>  <text:s/>x</text:p><text:p/>",
    );
    assert_eq!(
        paragraph_texts(&document),
        ["leading and inner", "a   b\tc\nd", " x", ""]
    );
}

#[test]
fn unicode_right_to_left_and_emoji_text_survive_unchanged() {
    let document = read_body(
        "<text:p>مرحبا بالعالم</text:p><text:p>שלום עולם</text:p><text:p>日本語 😀 Ünïcode</text:p><text:p>a &amp; b &lt; c &#x1F600;</text:p>",
    );
    assert_eq!(
        paragraph_texts(&document),
        [
            "مرحبا بالعالم",
            "שלום עולם",
            "日本語 😀 Ünïcode",
            "a & b < c 😀"
        ]
    );
    let paragraphs = paragraphs(&document);
    assert_eq!(paragraphs[0].style.direction, TextDirection::RightToLeft);
    assert_eq!(paragraphs[1].style.direction, TextDirection::RightToLeft);
    assert_eq!(paragraphs[2].style.direction, TextDirection::LeftToRight);
}

#[test]
fn a_page_break_before_a_paragraph_becomes_a_page_break_block() {
    let document = read_with(
        STYLES,
        "<text:p>one</text:p><text:p text:style-name=\"Broken\">two</text:p>",
    );
    assert!(matches!(blocks(&document)[1], DocumentBlock::PageBreak));
    assert_eq!(paragraph_texts(&document), ["one", "two"]);
}

#[test]
fn an_empty_document_is_valid_and_has_no_blocks() {
    let document = read_body("");
    assert!(blocks(&document).is_empty());
    assert!(document.diagnostics.is_empty());
}

#[test]
fn links_keep_inert_targets_and_report_the_rest() {
    let document = read_body(
        "<text:p><text:a xlink:href=\"https://example.com/a?b=1&amp;c=2\">web</text:a> <text:a xlink:href=\"mailto:a@example.com\">mail</text:a> <text:a xlink:href=\"javascript:alert(1)\">bad</text:a> <text:a xlink:href=\"file:///etc/passwd\">file</text:a> <text:a xlink:href=\"#Intro\">here</text:a></text:p>",
    );
    let links: Vec<_> = paragraphs(&document)[0]
        .runs
        .iter()
        .map(|run| run.link.as_ref().map(|link| link.target.as_str()))
        .collect();
    assert_eq!(
        links,
        [
            Some("https://example.com/a?b=1&c=2"),
            None,
            Some("mailto:a@example.com"),
            None,
            Some("#Intro")
        ]
    );
    assert_eq!(text(paragraphs(&document)[0]), "web mail bad file here");
    assert_eq!(diagnostic_constructs(&document), ["link target"]);
    assert!(document.diagnostics[0].message.starts_with("2 "));
}

#[test]
fn text_inside_sections_and_indexes_is_kept() {
    let document = read_body(
        "<text:section text:name=\"S\"><text:p>in section</text:p></text:section><text:table-of-content><text:table-of-content-source><text:index-title-template>Template</text:index-title-template></text:table-of-content-source><text:index-body><text:p>Entry 1</text:p></text:index-body></text:table-of-content>",
    );
    assert_eq!(paragraph_texts(&document), ["in section", "Entry 1"]);
}
