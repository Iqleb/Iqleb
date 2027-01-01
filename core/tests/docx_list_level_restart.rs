use super::docx_import_support::{fixture, list_body_parts, list_outputs, numbered};

fn numbering(restarts: [&str; 2]) -> String {
    let level = |index: u8, restart: &str| {
        format!(
            r#"<w:lvl w:ilvl="{index}"><w:start w:val="1"/>{restart}<w:numFmt w:val="decimal"/><w:lvlText w:val="%{}."/></w:lvl>"#,
            index + 1
        )
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="0">{}{}{}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
        level(0, ""),
        level(1, restarts[0]),
        level(2, restarts[1])
    )
}

fn markers(restarts: [&str; 2], levels: &[u8]) -> String {
    let body: String = levels
        .iter()
        .enumerate()
        .map(|(index, level)| numbered(1, *level, &format!("i{index}")))
        .collect();
    rendered(numbering(restarts), &body)
}

fn rendered(numbering: String, body: &str) -> String {
    let mut parts = list_body_parts(body);
    parts.extra[1] = ("word/numbering.xml", numbering);
    let (_temp, path) = fixture(&parts);
    list_outputs(&path)
        .1
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_level_with_restart_zero_never_restarts() {
    let restarts = [r#"<w:lvlRestart w:val="0"/>"#, ""];
    assert_eq!(markers(restarts, &[0, 1, 1, 0, 1, 1]), "1. 1. 2. 2. 3. 4.");
}

#[test]
fn a_level_restarts_only_after_its_named_level_or_a_higher_one() {
    let restarts = ["", r#"<w:lvlRestart w:val="1"/>"#];
    assert_eq!(
        markers(restarts, &[0, 1, 2, 1, 2, 0, 2]),
        "1. 1. 1. 2. 2. 2. 1."
    );
}

#[test]
fn a_restart_level_deeper_than_the_level_itself_changes_nothing() {
    let restarts = [r#"<w:lvlRestart w:val="3"/>"#, ""];
    assert_eq!(markers(restarts, &[0, 1, 0, 1]), "1. 1. 2. 1.");
}

#[test]
fn a_level_set_not_to_restart_keeps_counting_across_a_higher_start_override() {
    let restarts = [r#"<w:lvlRestart w:val="0"/>"#, ""];
    let numbering = numbering(restarts).replace(
        "</w:numbering>",
        r#"<w:num w:numId="2"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num></w:numbering>"#,
    );
    let body: String = [(1, 0), (1, 1), (1, 1), (2, 0), (2, 1)]
        .iter()
        .enumerate()
        .map(|(index, (num_id, level))| numbered(*num_id, *level, &format!("i{index}")))
        .collect();

    assert_eq!(rendered(numbering, &body), "1. 1. 2. 1. 3.");
}
