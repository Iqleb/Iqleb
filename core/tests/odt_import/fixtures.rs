use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{read_odt, Document, DocumentBlock, HeadingLevel, TextDirection};

use super::support::*;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("odt")
        .join(name)
}

fn read(name: &str) -> Document {
    read_odt(&fixture(name))
        .expect("the fixture reads")
        .document
}

#[test]
fn a_libreoffice_document_keeps_its_text_structure() {
    let document = read("libreoffice-report.odt");
    let texts = paragraph_texts(&document);
    assert_eq!(texts[0], "Quarterly report");
    assert_eq!(
        paragraphs(&document)[0].style.heading,
        Some(HeadingLevel::Level1)
    );
    assert!(texts.contains(&"Plain, bold, italic, underlined, struck and a link.".to_owned()));
    assert!(texts.contains(&"Bullet one".to_owned()));
    assert!(texts.contains(&"Inner b".to_owned()));
    assert!(texts.contains(&"Two spaces and a\nline break.".to_owned()));
    let styled = paragraphs(&document)[1];
    assert!(styled
        .runs
        .iter()
        .any(|run| run.style.bold && run.text == "bold"));
    assert!(styled
        .runs
        .iter()
        .any(|run| run.style.italic && run.text == "italic"));
    assert!(styled.runs.iter().any(|run| run
        .link
        .as_ref()
        .is_some_and(|link| link.target == "https://example.com/a?b=1&c=2")));
}

#[test]
fn a_libreoffice_document_keeps_lists_tables_and_right_to_left_text() {
    let document = read("libreoffice-report.odt");
    let numbered: Vec<_> = paragraphs(&document)
        .into_iter()
        .filter_map(|paragraph| {
            paragraph.list.as_ref().and_then(|item| {
                item.number
                    .map(|number| (item.level, number, text(paragraph)))
            })
        })
        .collect();
    assert_eq!(
        numbered,
        [
            (0, 1, "First".to_owned()),
            (0, 2, "Second".to_owned()),
            (1, 1, "Inner a".to_owned()),
            (1, 2, "Inner b".to_owned()),
            (0, 3, "Third".to_owned()),
        ]
    );
    let tables = tables(&document);
    assert_eq!(
        cell_texts(tables[0]),
        [
            vec!["Name", "Qty"],
            vec!["Apples", "3"],
            vec!["Merged footer", ""]
        ]
    );
    let arabic = paragraphs(&document)
        .into_iter()
        .find(|paragraph| text(paragraph).starts_with("مرحبا"))
        .expect("the Arabic paragraph");
    assert_eq!(arabic.style.direction, TextDirection::RightToLeft);
    assert_eq!(text(arabic), "مرحبا بالعالم، هذا نص عربي.");
    assert!(paragraph_texts(&document).contains(&"שלום עולם".to_owned()));
    assert!(paragraph_texts(&document)
        .contains(&"日本語のテキスト and emoji 😀 plus Ünïcode.".to_owned()));
    assert_eq!(
        diagnostic_constructs(&document),
        ["remote image", "table cell span"]
    );
}

#[test]
fn a_libreoffice_word_conversion_keeps_images_headers_pages_and_properties() {
    let document = read("libreoffice-word.odt");
    assert_eq!(document.metadata.title.as_deref(), Some("Word fixture"));
    assert_eq!(document.metadata.authors, ["Grace Hopper"]);
    let section = &document.sections[0];
    let header = &document.header_footers[section.headers.default.as_ref().expect("header")];
    let footer = &document.header_footers[section.footers.default.as_ref().expect("footer")];
    assert_eq!(text(&header.paragraphs[0]), "Running header");
    assert_eq!(text(&footer.paragraphs[0]), "Running footer");
    assert_eq!(document.media.len(), 1);
    let media = document.media.values().next().expect("an image");
    assert_eq!(media.media_type, "image/png");
    assert!(blocks(&document)
        .iter()
        .any(|block| matches!(block, DocumentBlock::Image(_))));
    assert!(blocks(&document)
        .iter()
        .any(|block| matches!(block, DocumentBlock::PageBreak)));
    assert_eq!(
        tables(&document)
            .into_iter()
            .map(cell_texts)
            .collect::<Vec<_>>(),
        [vec![vec!["r1c1", "r1c2"], vec!["r2c1", "r2c2"]]]
    );
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
}

#[test]
fn a_pandoc_document_keeps_notes_numbering_code_and_tables() {
    let document = read("pandoc-notes.odt");
    assert_eq!(document.metadata.title.as_deref(), Some("Pandoc fixture"));
    let texts = paragraph_texts(&document);
    assert!(texts.contains(&"Heading one".to_owned()));
    assert!(texts.contains(&"code block".to_owned()));
    assert!(texts.contains(&"  indented".to_owned()));
    assert_eq!(texts.last().map(String::as_str), Some("The footnote text."));
    let numbers: Vec<_> = paragraphs(&document)
        .into_iter()
        .filter_map(|paragraph| {
            paragraph
                .list
                .as_ref()
                .map(|item| (item.number, text(paragraph)))
        })
        .collect();
    assert_eq!(
        numbers,
        [
            (Some(4), "Fourth".to_owned()),
            (Some(5), "Fifth".to_owned()),
            (None, "nested bullet".to_owned())
        ]
    );
    assert_eq!(
        cell_texts(tables(&document)[0]),
        [vec!["A", "B"], vec!["1", "2"], vec!["٣", "4"]]
    );
    assert_eq!(document.media.len(), 1);
    assert_eq!(diagnostic_constructs(&document), ["footnote"]);
}
