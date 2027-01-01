use super::support::*;
use iqleb_core::rich_content::{
    DocumentBlock, HeadingLevel, ListItem, Paragraph, SimpleTable, TableCell, TableRow,
    MAX_EPUB_CHAPTER_BYTES,
};

fn nav_targets(nav: &str) -> Vec<String> {
    nav.split("<a href=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap().to_owned())
        .collect()
}

fn nav_of(package: &mut Package) -> String {
    package.text("OEBPS/nav.xhtml")
}

#[test]
fn chapters_split_at_top_level_headings() {
    let package = build(&document_of(vec![
        paragraph("preface"),
        heading(HeadingLevel::Level1, "One"),
        paragraph("a"),
        heading(HeadingLevel::Level2, "One point one"),
        paragraph("b"),
        heading(HeadingLevel::Level1, "Two"),
        paragraph("c"),
    ]));
    assert_eq!(package.chapters().len(), 3);
}

#[test]
fn the_top_level_is_the_shallowest_heading_present() {
    let package = build(&document_of(vec![
        heading(HeadingLevel::Level2, "A"),
        paragraph("a"),
        heading(HeadingLevel::Level3, "A.1"),
        heading(HeadingLevel::Level2, "B"),
        paragraph("b"),
    ]));
    assert_eq!(package.chapters().len(), 2);
}

#[test]
fn nested_headings_nest_in_the_table_of_contents() {
    let mut package = build(&document_of(vec![
        heading(HeadingLevel::Level1, "One"),
        heading(HeadingLevel::Level2, "One point one"),
        heading(HeadingLevel::Level3, "Deep"),
        heading(HeadingLevel::Level2, "One point two"),
        heading(HeadingLevel::Level1, "Two"),
    ]));
    let nav = nav_of(&mut package);
    assert_well_formed_xml("nav.xhtml", &nav);
    assert!(nav.contains("epub:type=\"toc\""));
    assert_eq!(nav.matches("<ol>").count(), 3, "{nav}");
    let one = nav.find(">One<").unwrap();
    let nested = nav.find(">One point one<").unwrap();
    let deep = nav.find(">Deep<").unwrap();
    let two = nav.find(">Two<").unwrap();
    assert!(one < nested && nested < deep && deep < two);
    assert!(nav.contains("href=\"chapter-0001.xhtml#h1\""));
    assert!(nav.contains("href=\"chapter-0002.xhtml#h5\""));
}

#[test]
fn every_navigation_target_exists_in_its_chapter() {
    let mut package = build(&document_of(vec![
        heading(HeadingLevel::Level1, "One"),
        heading(HeadingLevel::Level2, "Sub"),
        heading(HeadingLevel::Level1, "Two"),
    ]));
    let nav = nav_of(&mut package);
    let targets = nav_targets(&nav);
    assert_eq!(targets.len(), 3);
    for target in targets {
        let (file, id) = target.split_once('#').expect("a fragment");
        let chapter = package.text(&format!("OEBPS/{file}"));
        assert!(chapter.contains(&format!("id=\"{id}\"")), "{target}");
    }
}

#[test]
fn a_document_without_headings_gets_one_chapter_and_a_single_entry() {
    let mut package = build(&document_of(vec![paragraph("one"), paragraph("two")]));
    assert_eq!(package.chapters().len(), 1);
    let nav = nav_of(&mut package);
    assert_eq!(nav_targets(&nav), ["chapter-0001.xhtml"]);
    assert!(nav.contains(">fallback</a>"), "{nav}");
}

#[test]
fn an_empty_document_still_has_a_chapter_and_a_navigation_entry() {
    let mut package = build(&document_of(Vec::new()));
    assert_eq!(package.chapters().len(), 1);
    assert_well_formed_xml("chapter", &package.text("OEBPS/chapter-0001.xhtml"));
    assert_eq!(nav_targets(&nav_of(&mut package)).len(), 1);
}

#[test]
fn content_before_the_first_heading_stays_reachable_from_the_table_of_contents() {
    let mut package = build(&document_of(vec![
        paragraph("preface"),
        heading(HeadingLevel::Level1, "One"),
    ]));
    let hrefs = nav_targets(&nav_of(&mut package));
    assert_eq!(hrefs, ["chapter-0001.xhtml", "chapter-0002.xhtml#h1"]);
}

#[test]
fn a_long_book_splits_under_the_chapter_size_bound() {
    let filler = "word ".repeat(200);
    let blocks: Vec<DocumentBlock> = (0..1_200).map(|_| paragraph(&filler)).collect();
    let mut package = build(&document_of(blocks));
    let chapters = package.chapters();
    assert!(chapters.len() > 3, "{}", chapters.len());
    for name in chapters {
        let size = package.read(&name).len();
        assert!(size < MAX_EPUB_CHAPTER_BYTES + 4_096, "{name} is {size}");
    }
}

#[test]
fn headings_inside_lists_and_tables_do_not_split_or_enter_the_contents() {
    let item = |text: &str| {
        DocumentBlock::Paragraph(Paragraph {
            list: Some(ListItem {
                level: 0,
                number: None,
                marker: "-".to_owned(),
            }),
            ..text_paragraph(text)
        })
    };
    let table = DocumentBlock::Table(SimpleTable {
        rows: vec![TableRow {
            cells: vec![TableCell {
                paragraphs: vec![text_paragraph("cell")],
            }],
        }],
        ..SimpleTable::default()
    });
    let mut package = build(&document_of(vec![
        heading(HeadingLevel::Level1, "Only"),
        item("a"),
        item("b"),
        table,
        paragraph("after"),
    ]));
    assert_eq!(package.chapters().len(), 1);
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(chapter.contains("<ul>"));
    assert!(chapter.contains("<table>"));
    assert_well_formed_xml("chapter", &chapter);
}

#[test]
fn xhtml_chapters_use_self_closing_void_elements() {
    let mut package = build(&document_of(vec![
        paragraph("line one\nline two"),
        DocumentBlock::PageBreak,
    ]));
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(chapter.contains("line one<br/>line two"), "{chapter}");
    assert!(chapter.contains("<hr class=\"page-break\"/>"));
    assert!(!chapter.contains("<br>") && !chapter.contains("<hr class=\"page-break\">"));
    assert_well_formed_xml("chapter", &chapter);
}

#[test]
fn chapters_link_the_stylesheet_and_declare_their_language() {
    let mut document = document_of(vec![paragraph("x")]);
    document.metadata.language = Some("de".to_owned());
    let mut package = build(&document);
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(chapter.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>"));
    assert!(chapter.contains("<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>"));
    assert!(chapter.contains("lang=\"de\" xml:lang=\"de\""));
    assert!(package
        .text("OEBPS/style.css")
        .contains("white-space:pre-wrap"));
}

#[test]
fn struck_text_is_written_as_s() {
    use iqleb_core::rich_content::{Run, TextStyle};
    let block = DocumentBlock::Paragraph(Paragraph {
        runs: vec![Run {
            text: "old".to_owned(),
            style: TextStyle {
                strikethrough: true,
                ..TextStyle::default()
            },
            ..Run::default()
        }],
        ..Paragraph::default()
    });
    let mut package = build(&document_of(vec![block]));
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(chapter.contains("<s>old</s>"), "{chapter}");
}

#[test]
fn a_right_to_left_table_cell_keeps_its_direction() {
    use iqleb_core::rich_content::{ParagraphStyle, TextDirection};
    let mut package = build(&document_of(vec![DocumentBlock::Table(SimpleTable {
        rows: vec![TableRow {
            cells: vec![TableCell {
                paragraphs: vec![Paragraph {
                    style: ParagraphStyle {
                        direction: TextDirection::RightToLeft,
                        ..ParagraphStyle::default()
                    },
                    ..text_paragraph("مرحبا iPhone 15.")
                }],
            }],
        }],
        ..SimpleTable::default()
    })]));
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(
        chapter.contains("<td dir=\"rtl\">مرحبا iPhone 15.</td>"),
        "{chapter}"
    );
    assert_well_formed_xml("chapter", &chapter);
}
