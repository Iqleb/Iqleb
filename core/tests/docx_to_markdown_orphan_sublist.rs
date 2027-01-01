use super::docx_import_support::{fixture, list_body_parts, list_item, list_outputs, numbered};

const SUBLIST_NUMBERING: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%2)"/></w:lvl><w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%3."/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#;

fn plain(text: &str) -> String {
    list_item("", text)
}

fn sublist_output(body: &str) -> (String, String) {
    let mut parts = list_body_parts(body);
    parts.extra[1] = ("word/numbering.xml", SUBLIST_NUMBERING.to_owned());
    let (_temp, path) = fixture(&parts);
    list_outputs(&path)
}

fn markers(output: &str) -> Vec<String> {
    output
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.split_whitespace().next().unwrap_or("").to_owned())
        .collect()
}

#[test]
fn an_outer_item_after_an_orphan_sub_item_starts_a_new_list() {
    let body = [
        numbered(1, 0, "Step one"),
        numbered(1, 1, "sub a"),
        numbered(1, 1, "sub b"),
        plain("Note between the sub-items."),
        numbered(1, 1, "sub c"),
        numbered(1, 0, "Step two"),
    ]
    .concat();
    let (markdown, text) = sublist_output(&body);
    assert_eq!(markers(&text), ["1.", "a)", "b)", "Note", "c)", "2."]);
    assert_eq!(markers(&markdown), ["1.", "1.", "2.", "Note", "3.", "2)"]);
}

#[test]
fn an_outer_item_after_a_list_that_starts_deep_starts_a_new_list() {
    let body = [numbered(1, 1, "sub a"), numbered(1, 0, "Step one")].concat();
    let (markdown, text) = sublist_output(&body);
    assert_eq!(markers(&text), ["a)", "1."]);
    assert_eq!(markers(&markdown), ["1.", "1)"]);
}

#[test]
fn nested_items_with_open_parents_keep_one_delimiter() {
    let body = [
        numbered(1, 0, "Step one"),
        numbered(1, 1, "sub a"),
        numbered(1, 0, "Step two"),
        numbered(1, 1, "sub b"),
    ]
    .concat();
    let (markdown, _) = sublist_output(&body);
    assert_eq!(markers(&markdown), ["1.", "1.", "2.", "1."]);
}

#[test]
fn a_middle_level_after_a_deeper_item_with_the_same_parent_switches_the_delimiter() {
    let body = [
        numbered(1, 0, "Step one"),
        numbered(1, 2, "deep"),
        numbered(1, 1, "sub"),
    ]
    .concat();
    let (markdown, _) = sublist_output(&body);
    assert_eq!(markers(&markdown), ["1.", "1.", "1)"]);
}
