use super::docx_import_support::{fixture, list_parts_with_styles, LIST_STYLES};
use crate::common::to_markdown;
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::DocumentBlock;
use iqleb_core::rich_content::HeadingLevel;
use std::fs::{self};

#[test]
fn tracked_style_changes_keep_the_current_outline_level() {
    let styles = LIST_STYLES.replace(
        "</w:styles>",
        r#"<w:style w:type="paragraph" w:styleId="Promoted"><w:name w:val="Promoted"/><w:pPr><w:outlineLvl w:val="0"/><w:pPrChange w:id="3" w:author="Editor"><w:pPr><w:outlineLvl w:val="9"/></w:pPr></w:pPrChange></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Demoted"><w:name w:val="Demoted"/><w:pPr><w:pPrChange w:id="4" w:author="Editor"><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:pPrChange></w:pPr></w:style></w:styles>"#,
    );
    let body = r#"<w:p><w:pPr><w:pStyle w:val="Promoted"/></w:pPr><w:r><w:t>Promoted</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Demoted"/></w:pPr><w:r><w:t>Demoted</w:t></w:r></w:p>"#;
    let (_temp, path) = fixture(&list_parts_with_styles(body, styles));
    let document = read_docx(&path)
        .expect("DOCX with tracked style changes imports")
        .document;
    let headings = document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph.style.heading),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(headings, [Some(HeadingLevel::Level1), None]);
}

#[test]
fn direct_paragraph_outline_levels_override_inherited_styles() {
    let styles = LIST_STYLES.replace(
        "</w:styles>",
        r#"<w:style w:type="paragraph" w:styleId="Custom"><w:name w:val="custom"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style></w:styles>"#,
    );
    let direct = |style: &str, level: u8| {
        format!(
            r#"<w:p><w:pPr>{style}<w:outlineLvl w:val="{level}"/></w:pPr><w:r><w:t>direct {level}</w:t></w:r></w:p>"#
        )
    };
    let custom = r#"<w:pStyle w:val="Custom"/>"#;
    let body = [
        (0..6).map(|level| direct("", level)).collect::<String>(),
        direct("", 9),
        direct(custom, 9),
        direct(custom, 2),
        r#"<w:p><w:pPr><w:pStyle w:val="Custom"/></w:pPr><w:r><w:t>inherited control</w:t></w:r></w:p>"#
            .to_owned(),
        format!("<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>", direct(custom, 9)),
    ]
    .concat();
    let (_temp, path) = fixture(&list_parts_with_styles(&body, styles));
    let document = read_docx(&path)
        .expect("DOCX with direct outline levels imports")
        .document;
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    let mut headings = Vec::new();
    for block in blocks {
        match block {
            DocumentBlock::Paragraph(paragraph) => headings.push(paragraph.style.heading),
            DocumentBlock::Table(table) => headings.extend(
                table
                    .rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .flat_map(|cell| &cell.paragraphs)
                    .map(|paragraph| paragraph.style.heading),
            ),
            _ => {}
        }
    }
    assert_eq!(
        headings,
        [
            Some(HeadingLevel::Level1),
            Some(HeadingLevel::Level2),
            Some(HeadingLevel::Level3),
            Some(HeadingLevel::Level4),
            Some(HeadingLevel::Level5),
            Some(HeadingLevel::Level6),
            None,
            None,
            Some(HeadingLevel::Level3),
            Some(HeadingLevel::Level1),
            None,
        ]
    );
}

#[test]
fn paragraph_styles_inherit_the_heading_level_through_based_on() {
    let style = |id: &str, based_on: Option<&str>, outline: Option<u8>| {
        let based_on = based_on
            .map(|base| format!(r#"<w:basedOn w:val="{base}"/>"#))
            .unwrap_or_default();
        let outline = outline
            .map(|level| format!(r#"<w:outlineLvl w:val="{level}"/>"#))
            .unwrap_or_default();
        format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{id}"/>{based_on}<w:pPr>{outline}</w:pPr></w:style>"#
        )
    };
    let styles = LIST_STYLES.replace(
        "</w:styles>",
        &[
            style("Heading1", None, None),
            style("Heading3", None, None),
            style("Chapter", Some("Heading1"), None),
            style("ChapterChild", Some("Chapter"), None),
            style("OutlineTwo", None, Some(1)),
            style("OutlineChild", Some("OutlineTwo"), None),
            style("Demoted", Some("Heading1"), Some(9)),
            style("DemotedChild", Some("Demoted"), None),
            style("Retitled", Some("Heading1"), Some(2)),
            style("CycleA", Some("CycleB"), None),
            style("CycleB", Some("CycleA"), None),
            style("CycleHeadA", Some("CycleHeadB"), None),
            style("CycleHeadB", Some("CycleHeadA"), Some(0)),
            style("Orphan", Some("Missing"), None),
            style("Heading3Child", Some("Heading3"), None),
            "</w:styles>".to_owned(),
        ]
        .concat(),
    );
    let paragraph = |style: &str, outline: Option<u8>| {
        let outline = outline
            .map(|level| format!(r#"<w:outlineLvl w:val="{level}"/>"#))
            .unwrap_or_default();
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>{outline}</w:pPr><w:r><w:t>{style}</w:t></w:r></w:p>"#
        )
    };
    let body = [
        paragraph("Chapter", None),
        paragraph("ChapterChild", None),
        paragraph("OutlineChild", None),
        paragraph("Demoted", None),
        paragraph("DemotedChild", None),
        paragraph("Retitled", None),
        paragraph("CycleA", None),
        paragraph("CycleHeadA", None),
        paragraph("Orphan", None),
        paragraph("Heading3Child", None),
        paragraph("Chapter", Some(9)),
        paragraph("Orphan", Some(4)),
        format!(
            "<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>",
            paragraph("ChapterChild", None)
        ),
    ]
    .concat();
    let (_temp, path) = fixture(&list_parts_with_styles(&body, styles));
    let document = read_docx(&path)
        .expect("DOCX with based-on heading styles imports")
        .document;
    let mut headings = Vec::new();
    for block in document.sections.iter().flat_map(|section| &section.blocks) {
        match block {
            DocumentBlock::Paragraph(paragraph) => headings.push(paragraph.style.heading),
            DocumentBlock::Table(table) => headings.extend(
                table
                    .rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .flat_map(|cell| &cell.paragraphs)
                    .map(|paragraph| paragraph.style.heading),
            ),
            _ => {}
        }
    }
    assert_eq!(
        headings,
        [
            Some(HeadingLevel::Level1),
            Some(HeadingLevel::Level1),
            Some(HeadingLevel::Level2),
            None,
            None,
            Some(HeadingLevel::Level3),
            None,
            Some(HeadingLevel::Level1),
            None,
            Some(HeadingLevel::Level3),
            None,
            Some(HeadingLevel::Level5),
            Some(HeadingLevel::Level1),
        ]
    );
}

#[test]
fn a_style_named_heading_n_is_a_heading_whatever_its_id() {
    let named = |id: &str, name: &str, extra: &str| {
        format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/>{extra}</w:style>"#
        )
    };
    let styles = LIST_STYLES.replace(
        "</w:styles>",
        &[
            named("Ttulo1", "heading 1", ""),
            named("MyH", "Heading 2", ""),
            named("Heading3", "Heading 3", ""),
            named("Kid", "Kid", r#"<w:basedOn w:val="MyH"/>"#),
            named(
                "Demoted",
                "heading 1",
                r#"<w:pPr><w:outlineLvl w:val="9"/></w:pPr>"#,
            ),
            named(
                "Raised",
                "heading 1",
                r#"<w:pPr><w:outlineLvl w:val="2"/></w:pPr>"#,
            ),
            named("Heading4", "Plain", ""),
            "</w:styles>".to_string(),
        ]
        .concat(),
    );
    let paragraph = |id: &str, text: &str| {
        format!(r#"<w:p><w:pPr><w:pStyle w:val="{id}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
    };
    let body = [
        paragraph("Ttulo1", "localized id"),
        paragraph("MyH", "name Heading 2"),
        paragraph("Heading3", "id Heading3"),
        paragraph("Kid", "based on a name"),
        paragraph("Demoted", "demoted"),
        paragraph("Raised", "raised"),
        paragraph("Heading4", "id wins over name"),
    ]
    .concat();
    let (temp, path) = fixture(&list_parts_with_styles(&body, styles));
    let output = temp.path().join("named.md");
    to_markdown(&path, &output).expect("DOCX Markdown conversion");
    assert_eq!(
        fs::read_to_string(&output).expect("Markdown output"),
        "# localized id\n\n## name Heading 2\n\n### id Heading3\n\n## based on a name\n\ndemoted\n\n### raised\n\n#### id wins over name\n"
    );
}

#[test]
fn a_based_on_heading_style_is_a_markdown_heading_and_is_counted() {
    let styles = LIST_STYLES.replace(
        "</w:styles>",
        r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style><w:style w:type="paragraph" w:styleId="ChapterTitle"><w:name w:val="ChapterTitle"/><w:basedOn w:val="Heading1"/></w:style></w:styles>"#,
    );
    let body = r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Plain heading</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="ChapterTitle"/></w:pPr><w:r><w:t>Custom heading</w:t></w:r></w:p><w:p><w:r><w:t>Body text.</w:t></w:r></w:p>"#;
    let (temp, path) = fixture(&list_parts_with_styles(body, styles));
    let output = temp.path().join("based.md");
    to_markdown(&path, &output).expect("DOCX Markdown conversion");
    assert_eq!(
        fs::read_to_string(&output).expect("Markdown output"),
        "# Plain heading\n\n# Custom heading\n\nBody text.\n"
    );
    let headings = read_docx(&path)
        .expect("DOCX imports")
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter(|block| matches!(block, DocumentBlock::Paragraph(p) if p.style.heading.is_some()))
        .count();
    assert_eq!(headings, 2);
}
