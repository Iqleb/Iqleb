use super::support::*;
use iqleb_core::rich_content::Document;

const OUTLINE: &str = "<text:outline-style style:name=\"Outline\"><text:outline-level-style text:level=\"1\" style:num-format=\"1\" style:num-suffix=\".\"/><text:outline-level-style text:level=\"2\" style:num-format=\"1\" text:display-levels=\"2\"/><text:outline-level-style text:level=\"3\" style:num-format=\"a\" style:num-prefix=\"(\" style:num-suffix=\")\" text:start-value=\"3\"/><text:outline-level-style text:level=\"4\" style:num-format=\"1\" text:display-levels=\"4\"/><text:outline-level-style text:level=\"5\" style:num-format=\"\" text:display-levels=\"5\"/><text:outline-level-style text:level=\"6\" style:num-format=\"\" text:display-levels=\"2\" style:num-prefix=\"Appendix\" style:num-suffix=\":\"/><text:outline-level-style text:level=\"7\" style:num-format=\"01, 02, 03, ...\"/></text:outline-style><text:list-style style:name=\"Letters\"><text:list-level-style-number text:level=\"1\" style:num-format=\"A\" style:num-suffix=\")\"/></text:list-style><text:list-style style:name=\"Multi\"><text:list-level-style-number text:level=\"1\" style:num-format=\"1\" style:num-suffix=\".\"/><text:list-level-style-number text:level=\"2\" style:num-format=\"01, 02, 03, ...\" style:num-suffix=\".\" text:display-levels=\"2\"/><text:list-level-style-number text:level=\"3\" style:num-format=\"\" style:num-prefix=\"[\" style:num-suffix=\"]\" text:display-levels=\"3\"/></text:list-style><text:list-style style:name=\"Dots\"><text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"-\"/></text:list-style><style:style style:name=\"Lettered\" style:family=\"paragraph\" style:list-style-name=\"Letters\"/><style:style style:name=\"Unnumbered\" style:family=\"paragraph\" style:list-style-name=\"\"/><style:style style:name=\"Title_20_Two\" style:family=\"paragraph\" style:default-outline-level=\"2\"/><style:style style:name=\"Heading_20_2\" style:family=\"paragraph\"/><style:style style:name=\"Title_20_Child\" style:family=\"paragraph\" style:parent-style-name=\"Title_20_Two\"/><style:style style:name=\"Child\" style:family=\"paragraph\" style:parent-style-name=\"Unnumbered\"/>";

fn numbered(body: &str) -> Document {
    let mut package = Package::body("", body);
    package.styles = Some(styles(OUTLINE, ""));
    package.read().expect("the document reads")
}

fn texts(body: &str) -> Vec<String> {
    let document = numbered(body);
    assert!(paragraphs(&document)
        .iter()
        .all(|paragraph| paragraph.style.heading.is_none() || paragraph.list.is_none()));
    paragraph_texts(&document)
}

fn markers(body: &str) -> Vec<String> {
    let marker = |text: String| text.strip_suffix('x').unwrap().trim_end().to_owned();
    texts(body).into_iter().map(marker).collect()
}

fn h(level: usize) -> String {
    format!("<text:h text:outline-level=\"{level}\">x</text:h>")
}

fn levels(levels: &[usize]) -> Vec<String> {
    markers(&levels.iter().map(|level| h(*level)).collect::<String>())
}

#[test]
fn a_heading_keeps_the_number_of_its_outline_level() {
    assert_eq!(
        texts("<text:h text:outline-level=\"1\">One</text:h><text:p>Body</text:p><text:h text:outline-level=\"2\">Two</text:h>"),
        ["1. One", "Body", "1.1 Two"]
    );
}

#[test]
fn chapter_numbers_count_and_restart_as_in_libreoffice() {
    assert_eq!(
        levels(&[1, 2, 2, 3, 4, 1, 3, 2]),
        ["1.", "1.1", "1.2", "(c)", "1.2.c.1", "2.", "(c)", "2.2"]
    );
    assert_eq!(
        levels(&[4, 1, 4, 4, 3]),
        ["1.1.c.1", "2.", "2.1.c.1", "2.1.c.2", "(d)"]
    );
}

#[test]
fn a_heading_restarts_only_where_it_says_so() {
    let body = [
        &h(1),
        "<text:h text:outline-level=\"1\" text:restart-numbering=\"true\" text:start-value=\"7\">x</text:h>",
        &h(2),
        "<text:h text:outline-level=\"1\" text:start-value=\"20\">x</text:h>",
        "<text:h text:outline-level=\"1\" text:restart-numbering=\"true\">x</text:h>",
    ]
    .concat();
    assert_eq!(markers(&body), ["1.", "7.", "7.1", "8.", "1."]);
}

#[test]
fn a_heading_without_a_number_does_not_count() {
    let body = [
        &h(1),
        "<text:h text:outline-level=\"1\" text:is-list-header=\"true\">x</text:h>",
        "<text:h text:style-name=\"Unnumbered\" text:outline-level=\"1\">x</text:h>",
        "<text:h text:style-name=\"Child\" text:outline-level=\"1\">x</text:h>",
        &h(5),
        &h(1),
    ]
    .concat();
    assert_eq!(markers(&body), ["1.", "", "", "", "", "2."]);
    assert_eq!(texts(&h(5)), ["x"]);
}

#[test]
fn a_heading_of_level_zero_counts_as_level_one() {
    assert_eq!(levels(&[1, 0, 1]), ["1.", "2.", "3."]);
}

#[test]
fn a_paragraph_with_a_heading_style_and_a_heading_in_the_outline_list_are_numbered_too() {
    let body = [
        &h(1),
        "<text:p text:style-name=\"Title_20_Two\">x</text:p>",
        "<text:list text:style-name=\"Outline\"><text:list-item><text:h text:outline-level=\"1\">x</text:h></text:list-item></text:list>",
    ]
    .concat();
    assert_eq!(markers(&body), ["1.", "1.1", "2."]);
}

#[test]
fn a_stored_number_is_not_written_twice() {
    let stored = "<text:h text:outline-level=\"1\"><text:number>1.</text:number>Intro</text:h>";
    assert_eq!(texts(stored), ["1. Intro"]);
    assert_eq!(paragraph_texts(&read_body(stored)), ["1.Intro"]);
}

#[test]
fn a_heading_in_another_list_takes_the_number_of_that_list_and_is_no_chapter() {
    let within = |list: &str| {
        format!("<text:list text:style-name=\"{list}\"><text:list-item><text:h text:outline-level=\"1\">x</text:h></text:list-item></text:list>")
    };
    let body = [
        &h(1),
        &within("Letters"),
        &within("Dots"),
        "<text:h text:style-name=\"Lettered\" text:outline-level=\"1\">x</text:h>",
        &h(1),
    ]
    .concat();
    assert_eq!(markers(&body), ["1.", "A)", "", "2.", "3."]);
}

#[test]
fn an_empty_heading_shows_its_number_and_a_picture_does_not_split_it() {
    assert_eq!(texts("<text:h text:outline-level=\"1\"/>"), ["1."]);
    assert_eq!(
        texts("<text:h text:outline-level=\"1\"><draw:frame><draw:image xlink:href=\"Pictures/none.png\"/></draw:frame>Title</text:h>"),
        ["1. Title"]
    );
}

#[test]
fn a_document_without_numbered_levels_has_no_chapter_numbers() {
    assert_eq!(paragraph_texts(&read_body(&h(1))), ["x"]);
}

#[test]
fn a_very_long_prefix_is_cut() {
    let long = "Q".repeat(70);
    let level = |element: &str, name: &str, value: &str| {
        format!("<text:{element} text:level=\"1\" {name}=\"{value}\" style:num-format=\"1\" style:num-suffix=\"{long}\"/>")
    };
    let mut package = Package::body(
        "",
        &format!("{}<text:list text:style-name=\"N\"><text:list-item><text:p>y</text:p></text:list-item></text:list>", h(1)),
    );
    let outline = level("outline-level-style", "style:num-prefix", &long);
    let bullet = level("list-level-style-bullet", "text:bullet-char", &long);
    package.styles = Some(styles(
        &format!("<text:outline-style>{outline}</text:outline-style><text:list-style style:name=\"N\">{bullet}</text:list-style>"),
        "",
    ));
    let document = package.read().expect("the document reads");
    let cut = "Q".repeat(64);
    let found = paragraphs(&document);
    assert_eq!(text(found[0]), format!("{cut}1{cut} x"));
    assert_eq!(found[1].list.as_ref().unwrap().marker, cut);
}

#[test]
fn a_paragraph_whose_heading_style_declares_no_level_has_no_number() {
    let body = [
        &h(1),
        "<text:p text:style-name=\"Title_20_Child\">x</text:p>",
        "<text:p text:style-name=\"Heading_20_2\">x</text:p>",
        "<text:h text:style-name=\"Title_20_Child\" text:outline-level=\"2\">x</text:h>",
    ]
    .concat();
    assert_eq!(markers(&body), ["1.", "", "", "1.1"]);
}

#[test]
fn a_heading_in_a_footnote_or_a_text_box_is_no_chapter() {
    let within = |open: &str, close: &str| {
        let mut found = texts(&format!(
            "{}<text:p>t{open}{}{close}</text:p>{}",
            h(1),
            h(1),
            h(1)
        ));
        found.sort();
        found
    };
    let expected = ["1. x", "2. x", "t", "x"];
    assert_eq!(
        within(
            "<text:note><text:note-body>",
            "</text:note-body></text:note>"
        ),
        expected
    );
    assert_eq!(
        within(
            "<draw:frame><draw:text-box>",
            "</draw:text-box></draw:frame>"
        ),
        expected
    );
    assert_eq!(
        texts(&format!(
            "<draw:frame><draw:text-box>{}</draw:text-box></draw:frame>{}",
            h(1),
            h(1)
        )),
        ["x", "1. x"]
    );
}

#[test]
fn only_the_first_heading_of_an_outline_list_item_counts_and_the_item_may_restart() {
    let list = |item: &str, attributes: &str, content: &str| {
        format!("<text:list text:style-name=\"Outline\"><text:{item}{attributes}>{content}</text:{item}></text:list>")
    };
    let body = [
        list("list-header", "", &h(1)),
        list("list-item", "", &[h(1), h(1)].concat()),
        list("list-item", " text:start-value=\"7\"", &h(1)),
        h(1),
    ]
    .concat();
    assert_eq!(markers(&body), ["", "1.", "", "7.", "8."]);
}

#[test]
fn a_heading_that_holds_only_a_picture_keeps_its_number() {
    let picture = "<draw:frame><draw:image xlink:href=\"Pictures/none.png\"/></draw:frame>";
    let body = format!(
        "{}<text:h text:outline-level=\"1\">{picture}</text:h>{}",
        h(1),
        h(1)
    );
    assert_eq!(texts(&body), ["1. x", "2.", "3. x"]);
}

#[test]
fn a_picture_first_in_a_heading_on_a_new_page_leaves_the_number_with_the_title() {
    let mut package = Package::body(
        "<style:style style:name=\"Break\" style:family=\"paragraph\"><style:paragraph-properties fo:break-before=\"page\"/></style:style>",
        "<text:h text:style-name=\"Break\" text:outline-level=\"1\"><draw:frame><draw:text-box><text:p>Box</text:p></draw:text-box></draw:frame>Title</text:h>",
    );
    package.styles = Some(styles(OUTLINE, ""));
    let document = package.read().expect("the document reads");
    let found = paragraphs(&document);
    let headings: Vec<String> = found
        .iter()
        .filter(|paragraph| paragraph.style.heading.is_some())
        .map(|paragraph| text(paragraph))
        .collect();
    assert_eq!(headings, ["1. Title"]);
}

#[test]
fn a_level_without_digits_shows_its_text() {
    assert_eq!(levels(&[6]), ["Appendix:"]);
}

#[test]
fn a_number_format_that_is_not_supported_is_reported() {
    let document = numbered(&h(7));
    assert_eq!(paragraph_texts(&document), ["1 x"]);
    assert_eq!(
        diagnostic_constructs(&document),
        ["heading level", "chapter number format"]
    );
}

#[test]
fn headings_in_another_list_show_the_levels_above_and_a_wrapping_item_does_not_count() {
    let at = |depth: usize, content: &str| {
        format!(
            "<text:list text:style-name=\"Multi\" text:continue-numbering=\"true\">{}<text:list-item>{content}</text:list-item>{}</text:list>",
            "<text:list-item><text:list>".repeat(depth - 1),
            "</text:list></text:list-item>".repeat(depth - 1)
        )
    };
    let body = [1, 2, 2, 1, 3, 1, 2]
        .map(|depth| at(depth, &h(depth)))
        .concat();
    assert_eq!(
        markers(&body),
        ["1.", "1.1.", "1.2.", "2.", "[]", "3.", "3.1."]
    );
    let lettered = "<text:h text:style-name=\"Lettered\" text:outline-level=\"2\">x</text:h>";
    assert_eq!(
        markers(&[at(1, &h(1)), at(2, lettered)].concat()),
        ["1.", "1.1."]
    );
    assert_eq!(
        markers(&[at(2, &h(2)), at(1, &h(1))].concat()),
        ["1.1.", "2."]
    );
    assert_eq!(
        diagnostic_constructs(&numbered(&body)),
        ["chapter number format"]
    );
    let listed = numbered(
        &[1, 2, 1]
            .map(|depth| at(depth, "<text:p>x</text:p>"))
            .concat(),
    );
    let numbers: Vec<Option<u32>> = paragraphs(&listed)
        .iter()
        .map(|paragraph| paragraph.list.as_ref().unwrap().number)
        .collect();
    assert_eq!(numbers, [Some(1), Some(1), Some(2)]);
}
