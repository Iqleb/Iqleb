use super::docx_import_support::{fixture, list_body_parts, list_outputs, numbered};

const OVERRIDE_NUMBERING: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%2)"/></w:lvl><w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%3."/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2."/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId="2"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1/%2"/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%2)"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="1"><w:startOverride w:val="7"/></w:lvlOverride></w:num><w:num w:numId="2"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="5"/></w:lvlOverride></w:num><w:num w:numId="3"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="2"><w:startOverride w:val="4"/></w:lvlOverride></w:num><w:num w:numId="4"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="5"/></w:lvlOverride></w:num><w:num w:numId="5"><w:abstractNumId w:val="2"/><w:lvlOverride w:ilvl="1"><w:startOverride w:val="7"/></w:lvlOverride></w:num></w:numbering>"#;

fn markers(output: &str) -> String {
    output
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.split_whitespace().next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join(" ")
}

fn override_numbers(num_id: u32, levels: &[u8]) -> (String, String) {
    let body: String = levels
        .iter()
        .enumerate()
        .map(|(index, level)| numbered(num_id, *level, &format!("i{index}")))
        .collect();
    let mut parts = list_body_parts(&body);
    parts.extra[1] = ("word/numbering.xml", OVERRIDE_NUMBERING.to_owned());
    let (_temp, path) = fixture(&parts);
    let (markdown, text) = list_outputs(&path);
    (markers(&markdown), markers(&text))
}

#[test]
fn a_sub_level_override_applies_to_its_first_use_only() {
    let (markdown, text) = override_numbers(1, &[0, 1, 1, 0, 1, 1, 0]);
    assert_eq!(text, "1. 7) 8) 2. 1) 2) 3.");
    assert_eq!(markdown, "1. 7. 8. 2. 1. 2. 3.");
}

#[test]
fn a_level_zero_override_starts_the_list_once() {
    let (markdown, text) = override_numbers(2, &[0, 1, 0, 1, 0]);
    assert_eq!(text, "5. 1) 6. 1) 7.");
    assert_eq!(markdown, "5. 1. 6. 1. 7.");
}

#[test]
fn a_level_two_override_applies_to_its_first_use_only() {
    let (_, text) = override_numbers(3, &[0, 1, 2, 2, 1, 2, 0, 1, 2]);
    assert_eq!(text, "1. 1) 4. 5. 2) 1. 2. 1) 1.");
}

#[test]
fn a_parent_level_not_yet_used_shows_its_override() {
    let (_, text) = override_numbers(4, &[1]);
    assert_eq!(text, "5.1.");
}

#[test]
fn a_deeper_level_referenced_after_its_restart_shows_the_level_start() {
    let (_, text) = override_numbers(5, &[0, 1, 0]);
    assert_eq!(text, "1/7 7) 2/1");
}

#[test]
fn a_sub_level_override_applies_once_for_every_level_below_a_restart() {
    let (_, text) = override_numbers(3, &[0, 2, 1, 2, 0, 2]);
    assert_eq!(text, "1. 4. 1) 1. 2. 1.");
}
