use iqleb_core::rich_content::{read_rtf_bytes, DocumentBlock};

const NUMBERS: &str = "{\\*\\listtable{\\list\
    {\\listlevel\\levelnfc4}{\\listlevel\\levelnfc2\\levelnfcn2}{\\listlevel\\levelnfc3}\
    {\\listlevel\\levelnfc1}{\\listlevel\\levelnfc0}{\\listlevel\\levelnfc5}\\listid1}}\
    {\\*\\listoverridetable{\\listoverride\\listid1\\ls1}}";

fn markers(body: &str) -> Vec<String> {
    read_rtf_bytes(format!("{{\\rtf1\\ansi {body}}}").as_bytes())
        .expect("the RTF reads")
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph.list.as_ref(),
            _ => None,
        })
        .map(|item| item.marker.clone())
        .collect()
}

#[test]
fn every_level_keeps_its_letter_or_roman_format() {
    let items: String = [0, 1, 1, 0, 2, 3, 4, 5]
        .iter()
        .map(|level| format!("\\pard\\ls1\\ilvl{level} x\\par "))
        .collect();
    assert_eq!(
        markers(&format!("{NUMBERS}{items}")),
        ["a.", "i.", "ii.", "b.", "A.", "I.", "1.", "1."]
    );
}

#[test]
fn letters_after_z_repeat_as_word_shows_them() {
    let items = "\\pard\\ls1 x\\par ".repeat(28);
    let markers = markers(&format!("{NUMBERS}{items}"));
    assert_eq!(markers[25..], ["z.", "aa.", "bb."]);
}

#[test]
fn legacy_number_groups_keep_their_format() {
    let item = |words: &str| {
        markers(&format!(
            "\\pard{{\\*\\pn{words}}}x\\par \\pard{{\\*\\pn{words}}}x\\par "
        ))
    };
    assert_eq!(item("\\pnlvlbody\\pnlcltr"), ["a.", "b."]);
    assert_eq!(item("\\pnucltr\\pnlvlbody"), ["A.", "B."]);
    assert_eq!(item("\\pnlvlbody\\pnlcrm"), ["i.", "ii."]);
    assert_eq!(item("\\pnlvlbody\\pnucrm"), ["I.", "II."]);
    assert_eq!(item("\\pnlvlbody\\pndec"), ["1.", "2."]);
    assert_eq!(item("\\pnlvlbody"), ["1.", "2."]);
    assert_eq!(item("\\pnlvlblt"), ["\u{2022}", "\u{2022}"]);
}

fn started_list(levels: &str, overrides: &str) -> String {
    format!(
        "{{\\*\\listtable{{\\list{levels}\\listid7}}}}\
        {{\\*\\listoverridetable{{\\listoverride\\listid7{overrides}\\ls1}}\
        {{\\listoverride\\listid7\\listoverridecount0\\ls2}}}}"
    )
}

fn items(list: u8, levels: &[u8]) -> String {
    levels
        .iter()
        .map(|level| format!("\\pard\\ls{list}\\ilvl{level} x\\par "))
        .collect()
}

#[test]
fn a_list_keeps_the_start_value_of_each_level() {
    let list = started_list(
        "{\\listlevel\\levelnfc0\\levelstartat5}{\\listlevel\\levelstartat26\\levelnfc3}\
        {\\listlevel\\levelnfc0\\levelstartat0}{\\listlevel\\levelnfc0\\levelstartat-3}",
        "\\listoverridecount0",
    );
    assert_eq!(
        markers(&format!(
            "{list}{}",
            items(1, &[0, 0, 1, 1, 0, 1, 2, 2, 3, 3])
        )),
        ["5.", "6.", "Z.", "AA.", "7.", "Z.", "0.", "1.", "1.", "2."]
    );
}

#[test]
fn a_list_override_replaces_the_start_value_of_its_own_list_only() {
    let list = started_list(
        "{\\listlevel\\levelnfc0\\levelstartat5}{\\listlevel\\levelnfc4\\levelstartat2}",
        "\\listoverridecount1{\\lfolevel\\listoverridestartat\\levelstartat9}",
    );
    assert_eq!(
        markers(&format!(
            "{list}{}{}",
            items(1, &[0, 0, 1]),
            items(2, &[0, 1])
        )),
        ["9.", "10.", "b.", "5.", "b."]
    );
}

#[test]
fn a_legacy_number_group_keeps_its_start_value() {
    let item = "\\pard{\\*\\pn\\pnlvlbody\\pndec\\pnstart5}x\\par ";
    assert_eq!(markers(&item.repeat(2)), ["5.", "6."]);
    let other = item.replace("pnstart5", "pnstart10");
    assert_eq!(
        markers(&format!(
            "{}\\pard text\\par {}",
            item.repeat(2),
            other.repeat(2)
        )),
        ["5.", "6.", "10.", "11."]
    );
}

#[test]
fn a_start_value_above_the_limit_of_word_is_not_used() {
    for (start, expected) in [
        (32767, ["32767.", "32768."]),
        (32768, ["1.", "2."]),
        (2147483647, ["1.", "2."]),
    ] {
        let levels = format!("{{\\listlevel\\levelnfc0\\levelstartat{start}}}");
        let list = started_list(&levels, "\\listoverridecount0");
        assert_eq!(markers(&format!("{list}{}", items(1, &[0, 0]))), expected);
    }
}
