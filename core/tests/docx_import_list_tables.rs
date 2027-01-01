use super::docx_import_support::{
    fixture, list_body_parts, list_item, note, note_reference, notes_part, notes_parts, numbered,
    read_notes,
};
use iqleb_core::rich_content::{read_docx, Document, DocumentBlock, SimpleTable};

const INDENTED_NUMBERING: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/><w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#;

fn table(indent: &str) -> String {
    format!(
        r#"<w:tbl><w:tblPr>{indent}</w:tblPr><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
    )
}

fn indent(twips: u32) -> String {
    format!(r#"<w:tblInd w:w="{twips}" w:type="dxa"/>"#)
}

const SHARED_INDENT_NUMBERING: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#;

fn levels(body: &str) -> Vec<Option<u8>> {
    levels_in(INDENTED_NUMBERING, body)
}

fn levels_in(numbering: &str, body: &str) -> Vec<Option<u8>> {
    let mut parts = list_body_parts(body);
    parts.extra[1] = ("word/numbering.xml", numbering.to_owned());
    let (_temp, path) = fixture(&parts);
    tables(&read_docx(&path).expect("DOCX imports").document)
}

fn tables(document: &Document) -> Vec<Option<u8>> {
    document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Table(SimpleTable { list_level, .. }) => Some(*list_level),
            _ => None,
        })
        .collect()
}

#[test]
fn a_table_indented_to_its_item_text_belongs_to_the_item() {
    let body = numbered(1, 0, "a") + &table(&indent(720));
    assert_eq!(levels(&body), [Some(0)]);
}

#[test]
fn a_table_indented_to_an_outer_level_after_a_sub_item_belongs_to_the_outer_item() {
    let sub = numbered(1, 1, "b");
    assert_eq!(
        levels(&(numbered(1, 0, "a") + &sub + &table(&indent(720)))),
        [Some(0)]
    );
    assert_eq!(
        levels(&(numbered(1, 0, "a") + &sub + &table(&indent(1440)))),
        [Some(1)]
    );
}

#[test]
fn a_table_that_does_not_match_an_item_is_not_in_one() {
    let item = numbered(1, 0, "a");
    assert_eq!(levels(&(item.clone() + &table(&indent(500)))), [None]);
    assert_eq!(levels(&(item.clone() + &table(""))), [None]);
    assert_eq!(
        levels(&(item.clone() + &table(r#"<w:tblInd w:w="720" w:type="pct"/>"#))),
        [None]
    );
    assert_eq!(
        levels(&(item + &list_item("", "plain") + &table(&indent(720)))),
        [None]
    );
    assert_eq!(levels(&table(&indent(720))), [None]);
}

#[test]
fn the_first_level_with_a_matching_indent_owns_the_table() {
    let body = numbered(1, 0, "a") + &table(&indent(720));
    assert_eq!(levels_in(SHARED_INDENT_NUMBERING, &body), [Some(0)]);
}

#[test]
fn a_table_indent_without_a_type_is_in_twips() {
    let body = numbered(1, 0, "a") + &table(r#"<w:tblInd w:w="720"/>"#);
    assert_eq!(levels(&body), [Some(0)]);
}

#[test]
fn a_table_after_an_item_table_stays_in_the_item() {
    let body = numbered(1, 0, "a") + &table(&indent(720)) + &table(&indent(720));
    assert_eq!(levels(&body), [Some(0), Some(0)]);
}

#[test]
fn a_footnote_table_is_never_in_a_list_item() {
    let body = format!(
        "{}<w:p><w:r><w:t>text</w:t></w:r>{}</w:p>",
        numbered(1, 0, "a"),
        note_reference("footnote", "2")
    );
    let notes = note("footnote", "2", "", &table(&indent(720)));
    let mut parts = notes_parts(&body, vec![notes_part("footnote", &notes)]);
    parts
        .extra
        .push(("word/numbering.xml", INDENTED_NUMBERING.to_owned()));
    assert_eq!(tables(&read_notes(&parts)), [None]);
}

#[test]
fn a_level_indented_with_start_keeps_its_paragraphs_as_left_does() {
    use super::docx_import_support::list_outputs;
    let outputs = ["left", "start"].map(|name| {
        let under = list_item(&format!(r#"<w:ind w:{name}="720"/>"#), "para under");
        let body = numbered(1, 0, "one") + &under + &numbered(1, 0, "two");
        let mut parts = list_body_parts(&body);
        let numbering = INDENTED_NUMBERING.replace("w:left", &format!("w:{name}"));
        parts.extra[1] = ("word/numbering.xml", numbering);
        let (_temp, path) = fixture(&parts);
        list_outputs(&path).0
    });
    assert!(outputs[0].contains("\n  para under"), "{}", outputs[0]);
    assert_eq!(outputs[1], outputs[0]);
}
