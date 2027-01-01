use super::support::*;

const LIST_STYLES: &str = "<text:list-style style:name=\"Bullets\"><text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"•\"/><text:list-level-style-bullet text:level=\"2\" text:bullet-char=\"◦\"/></text:list-style>\
<text:list-style style:name=\"Numbers\"><text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"1\"/><text:list-level-style-number text:level=\"2\" style:num-suffix=\")\" style:num-format=\"a\"/></text:list-style>\
<text:list-style style:name=\"Roman\"><text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"i\" text:start-value=\"3\"/></text:list-style>";

fn items(document: &iqleb_core::rich_content::Document) -> Vec<(u8, Option<u32>, String, String)> {
    paragraphs(document)
        .into_iter()
        .map(|paragraph| {
            let item = paragraph.list.as_ref().expect("a list item");
            (
                item.level,
                item.number,
                item.marker.clone(),
                text(paragraph),
            )
        })
        .collect()
}

#[test]
fn nested_bullet_lists_keep_levels_and_markers() {
    let document = read_with(
        LIST_STYLES,
        "<text:list text:style-name=\"Bullets\"><text:list-item><text:p>one</text:p><text:list><text:list-item><text:p>inner</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>two</text:p></text:list-item></text:list>",
    );
    assert_eq!(
        items(&document),
        [
            (0, None, "•".to_owned(), "one".to_owned()),
            (1, None, "◦".to_owned(), "inner".to_owned()),
            (0, None, "•".to_owned(), "two".to_owned()),
        ]
    );
}

#[test]
fn numbered_lists_count_and_nested_levels_restart() {
    let document = read_with(
        LIST_STYLES,
        "<text:list text:style-name=\"Numbers\"><text:list-item><text:p>a</text:p><text:list><text:list-item><text:p>x</text:p></text:list-item><text:list-item><text:p>y</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>b</text:p><text:list><text:list-item><text:p>z</text:p></text:list-item></text:list></text:list-item></text:list>",
    );
    assert_eq!(
        items(&document),
        [
            (0, Some(1), "1.".to_owned(), "a".to_owned()),
            (1, Some(1), "a)".to_owned(), "x".to_owned()),
            (1, Some(2), "b)".to_owned(), "y".to_owned()),
            (0, Some(2), "2.".to_owned(), "b".to_owned()),
            (1, Some(1), "a)".to_owned(), "z".to_owned()),
        ]
    );
}

#[test]
fn start_values_and_continued_numbering_are_honoured() {
    let document = read_with(
        LIST_STYLES,
        "<text:list text:style-name=\"Roman\"><text:list-item><text:p>r1</text:p></text:list-item><text:list-item text:start-value=\"9\"><text:p>r2</text:p></text:list-item></text:list><text:p>gap</text:p><text:list text:style-name=\"Numbers\"><text:list-item><text:p>n1</text:p></text:list-item></text:list><text:list text:style-name=\"Numbers\" text:continue-numbering=\"true\"><text:list-item><text:p>n2</text:p></text:list-item></text:list><text:list text:style-name=\"Numbers\"><text:list-item><text:p>n3</text:p></text:list-item></text:list>",
    );
    let numbers: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| {
            paragraph
                .list
                .as_ref()
                .map(|item| (item.number, item.marker.clone()))
        })
        .collect();
    assert_eq!(
        numbers,
        [
            Some((Some(3), "iii.".to_owned())),
            Some((Some(9), "ix.".to_owned())),
            None,
            Some((Some(1), "1.".to_owned())),
            Some((Some(2), "2.".to_owned())),
            Some((Some(1), "1.".to_owned())),
        ]
    );
}

#[test]
fn a_list_without_a_style_is_a_bullet_list() {
    let document =
        read_body("<text:list><text:list-item><text:p>x</text:p></text:list-item></text:list>");
    assert_eq!(
        items(&document),
        [(0, None, "•".to_owned(), "x".to_owned())]
    );
}

#[test]
fn a_heading_inside_a_list_item_stays_a_heading() {
    let document = read_with(
        LIST_STYLES,
        "<text:list text:style-name=\"Numbers\"><text:list-item><text:h text:outline-level=\"2\">Head</text:h></text:list-item></text:list>",
    );
    let paragraph = paragraphs(&document)[0];
    assert!(paragraph.style.heading.is_some());
    assert!(paragraph.list.is_none());
}
