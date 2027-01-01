use super::support::*;
use iqleb_core::rich_content::{
    Document, DocumentBlock, HeadingLevel, ListItem, Metadata, Paragraph, ParagraphStyle,
    SimpleTable, TableCell, TableRow, PAGE_BREAK_MARKER,
};

const MARKDOWN: &str = "# Title\n\nText with *em*, **strong** and `code` and [a link](https://example.com).\n\n## Lists\n\n- one\n  - nested\n- two\n\n1. first\n2. second\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";

#[test]
fn markdown_converts_to_semantic_html5() {
    let (html, _) = convert_to_html("notes.md", MARKDOWN.as_bytes());
    assert_well_formed(&html);
    assert_inert(&html);
    assert!(html.contains("<title>Title</title>"), "{html}");
    assert!(html.contains("<h1 dir=\"ltr\">Title</h1>"));
    assert!(html.contains("<h2 dir=\"ltr\">Lists</h2>"));
    assert!(html.contains("<em>em</em>"));
    assert!(html.contains("<strong>strong</strong>"));
    assert!(html.contains("<code>code</code>"));
    assert!(html.contains("<a href=\"https://example.com\" rel=\"noopener noreferrer\">a link</a>"));
    assert!(html.contains(
        "<ul>\n<li dir=\"ltr\">one<ul>\n<li dir=\"ltr\">nested</li>\n</ul>\n</li>\n<li dir=\"ltr\">two</li>\n</ul>\n"
    ));
    assert!(html.contains("<ol>\n<li dir=\"ltr\">first</li>\n<li dir=\"ltr\">second</li>\n</ol>\n"));
    assert!(html.contains(
        "<table>\n<thead>\n<tr><th>a</th><th>b</th></tr>\n</thead>\n<tbody>\n<tr><td>1</td><td>2</td></tr>\n</tbody>\n</table>\n"
    ));
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    let first = convert_to_html("notes.md", MARKDOWN.as_bytes());
    let second = convert_to_html("notes.md", MARKDOWN.as_bytes());
    assert_eq!(first.0, second.0);
}

#[test]
fn the_title_comes_from_metadata_then_the_first_heading_then_the_file_name() {
    let heading = DocumentBlock::Paragraph(Paragraph {
        style: ParagraphStyle {
            heading: Some(HeadingLevel::Level2),
            ..ParagraphStyle::default()
        },
        ..text_paragraph("  First   heading ")
    });
    let mut document = document_of(vec![heading, DocumentBlock::Paragraph(text_paragraph("x"))]);
    assert!(render(&document).contains("<title>First heading</title>"));
    document.metadata = Metadata {
        title: Some("Declared".to_owned()),
        ..Metadata::default()
    };
    assert!(render(&document).contains("<title>Declared</title>"));
    let plain = document_of(vec![DocumentBlock::Paragraph(text_paragraph("x"))]);
    assert!(render(&plain).contains("<title>fallback</title>"));
    let (html, _) = convert_to_html("meeting notes.txt", b"just text\n");
    assert!(html.contains("<title>meeting notes</title>"), "{html}");
}

#[test]
fn language_is_written_only_when_well_formed() {
    let mut document = document_of(vec![DocumentBlock::Paragraph(text_paragraph("x"))]);
    document.metadata.language = Some("ar-EG".to_owned());
    assert!(render(&document).contains("<html lang=\"ar-EG\">"));
    for bad in [
        "en_US",
        "\"><script>",
        "",
        "x",
        "english-language-tag-too-long",
    ] {
        document.metadata.language = Some(bad.to_owned());
        assert!(render(&document).contains("<html>\n"), "{bad}");
    }
}

#[test]
fn a_page_break_is_a_visible_separator() {
    let (html, _) = convert_to_html(
        "pages.md",
        format!("before\n\n{PAGE_BREAK_MARKER}\n\nafter\n").as_bytes(),
    );
    assert!(html.contains("<hr class=\"page-break\">"), "{html}");
    assert_well_formed(&html);
}

#[test]
fn ordered_lists_keep_their_numbers() {
    let item = |number: u32, level: u8| {
        DocumentBlock::Paragraph(Paragraph {
            list: Some(ListItem {
                level,
                number: Some(number),
                marker: format!("{number}."),
            }),
            ..text_paragraph("item")
        })
    };
    let html = render(&document_of(vec![item(3, 0), item(4, 0), item(9, 0)]));
    assert!(html.contains("<ol start=\"3\">\n<li dir=\"ltr\">item</li>\n<li dir=\"ltr\">item</li>\n<li dir=\"ltr\" value=\"9\">item</li>\n</ol>\n"), "{html}");
    assert_well_formed(&html);
}

#[test]
fn a_list_kind_change_starts_a_new_list() {
    let bullet = DocumentBlock::Paragraph(Paragraph {
        list: Some(ListItem {
            level: 0,
            number: None,
            marker: "•".to_owned(),
        }),
        ..text_paragraph("bullet")
    });
    let numbered = DocumentBlock::Paragraph(Paragraph {
        list: Some(ListItem {
            level: 0,
            number: Some(1),
            marker: "1.".to_owned(),
        }),
        ..text_paragraph("numbered")
    });
    let html = render(&document_of(vec![bullet, numbered]));
    assert!(html.contains("</ul>\n<ol>\n"), "{html}");
    assert_well_formed(&html);
}

#[test]
fn table_cells_with_several_paragraphs_use_paragraph_elements() {
    let table = SimpleTable {
        rows: vec![TableRow {
            cells: vec![
                TableCell {
                    paragraphs: vec![text_paragraph("one"), text_paragraph("two")],
                },
                TableCell::default(),
            ],
        }],
        ..SimpleTable::default()
    };
    let html = render(&document_of(vec![DocumentBlock::Table(table)]));
    assert!(
        html.contains("<tr><td><p dir=\"ltr\">one</p><p dir=\"ltr\">two</p></td><td></td></tr>"),
        "{html}"
    );
    assert_well_formed(&html);
}

#[test]
fn an_empty_document_is_still_valid() {
    let html = render(&Document::default());
    assert_well_formed(&html);
    assert!(html.contains("<title>fallback</title>"));
}

#[test]
fn metadata_becomes_head_elements() {
    let mut document = document_of(vec![DocumentBlock::Paragraph(text_paragraph("x"))]);
    document.metadata.authors = vec!["Ada \"A\" <Lovelace>".to_owned()];
    document.metadata.description = Some("About & more".to_owned());
    document.metadata.keywords = vec!["a".to_owned(), "b".to_owned()];
    let html = render(&document);
    assert!(html.contains("<meta name=\"author\" content=\"Ada &quot;A&quot; &lt;Lovelace&gt;\">"));
    assert!(html.contains("<meta name=\"description\" content=\"About &amp; more\">"));
    assert!(html.contains("<meta name=\"keywords\" content=\"a, b\">"));
}

#[test]
fn a_cell_with_one_paragraph_keeps_its_direction_and_alignment() {
    use iqleb_core::rich_content::{ParagraphAlignment, TextDirection};
    let styled = |text: &str, direction, alignment| TableCell {
        paragraphs: vec![Paragraph {
            style: ParagraphStyle {
                direction,
                alignment,
                ..ParagraphStyle::default()
            },
            ..text_paragraph(text)
        }],
    };
    let (ltr, rtl) = (TextDirection::LeftToRight, TextDirection::RightToLeft);
    let start = ParagraphAlignment::Start;
    let table = |direction, cells| {
        render(&document_of(vec![DocumentBlock::Table(SimpleTable {
            direction,
            rows: vec![TableRow { cells }],
            ..SimpleTable::default()
        })]))
    };
    let html = table(
        ltr,
        vec![
            styled("a", ltr, start),
            styled("b", rtl, start),
            styled("c", ltr, ParagraphAlignment::Center),
            styled("", rtl, ParagraphAlignment::End),
            TableCell::default(),
        ],
    );
    assert!(html.contains("<tr><td>a</td><td dir=\"rtl\">b</td><td dir=\"ltr\" class=\"center\">c</td><td></td><td></td></tr>"), "{html}");
    assert_well_formed(&html);
    let html = table(rtl, vec![styled("a", rtl, start), styled("b", ltr, start)]);
    assert!(
        html.contains("<tr><td>a</td><td dir=\"ltr\">b</td></tr>"),
        "{html}"
    );
}
