use super::support::*;
use iqleb_core::rich_content::{read_fb2, DocumentBlock, HeadingLevel};
use tempfile::TempDir;

fn alice() -> iqleb_core::rich_content::Document {
    read_fb2(&fixture("gutenberg-alice.fb2"))
        .expect("read fixture")
        .document
}

#[test]
fn the_description_becomes_metadata() {
    let document = alice();
    let metadata = &document.metadata;
    assert_eq!(
        metadata.title.as_deref(),
        Some("Alice's Adventures in Wonderland")
    );
    assert_eq!(metadata.authors, ["Lewis Carroll"]);
    assert_eq!(metadata.language.as_deref(), Some("en"));
    assert_eq!(metadata.keywords, ["fantasy", "rabbit"]);
    assert_eq!(
        metadata.description.as_deref(),
        Some("A girl follows a white rabbit.\nPublic domain.")
    );
}

#[test]
fn chapters_keep_their_order_and_heading_levels() {
    let document = alice();
    let headings: Vec<_> = paragraphs(&document)
        .into_iter()
        .filter_map(|paragraph| {
            paragraph
                .style
                .heading
                .map(|level| (level, text(paragraph)))
        })
        .collect();
    assert_eq!(
        headings,
        [
            (
                HeadingLevel::Level1,
                "Alice's Adventures in Wonderland".to_owned()
            ),
            (
                HeadingLevel::Level1,
                "Chapter I Down the Rabbit-Hole".to_owned()
            ),
            (HeadingLevel::Level2, "The Fall".to_owned()),
            (
                HeadingLevel::Level1,
                "Chapter II The Pool of Tears".to_owned()
            ),
            (HeadingLevel::Level1, "Notes".to_owned()),
            (HeadingLevel::Level1, "1".to_owned()),
        ]
    );
}

#[test]
fn poems_epigraphs_and_cites_are_quoted_paragraphs() {
    let document = alice();
    let quoted: Vec<_> = paragraphs(&document)
        .into_iter()
        .filter(|paragraph| paragraph.style.name.as_deref() == Some("Quote"))
        .map(text)
        .collect();
    assert_eq!(
        quoted,
        [
            "All in the golden afternoon",
            "Full leisurely we glide;",
            "Lewis Carroll",
            "\"What is the use of a book,\" thought Alice, \"without pictures?\"",
        ]
    );
}

#[test]
fn inline_emphasis_strong_and_links_are_kept() {
    let document = alice();
    let paragraphs = paragraphs(&document);
    let opening = paragraphs
        .iter()
        .find(|paragraph| text(paragraph).starts_with("Alice was"))
        .expect("opening paragraph");
    assert!(opening
        .runs
        .iter()
        .any(|run| run.text == "very" && run.style.italic));
    assert!(opening
        .runs
        .iter()
        .any(|run| run.text == "bank" && run.style.bold));
    assert!(opening.runs.iter().all(|run| run.link.is_none()));
    let linked = paragraphs
        .iter()
        .flat_map(|paragraph| &paragraph.runs)
        .find_map(|run| {
            run.link
                .as_ref()
                .map(|link| (run.text.as_str(), link.target.as_str()))
        });
    assert_eq!(
        linked,
        Some(("Project Gutenberg", "https://www.gutenberg.org/ebooks/11"))
    );
}

#[test]
fn notes_follow_the_main_body_after_a_page_break() {
    let document = alice();
    let blocks = blocks(&document);
    let page_break = blocks
        .iter()
        .position(|block| matches!(block, DocumentBlock::PageBreak))
        .expect("page break");
    let last_chapter = paragraph_texts(&document)
        .iter()
        .position(|text| text == "Curiouser and curiouser!")
        .expect("main text");
    assert!(page_break > last_chapter);
    assert_eq!(
        paragraph_texts(&document).last().map(String::as_str),
        Some("A riverbank near Oxford.")
    );
    assert!(diagnostic_constructs(&document).contains(&"footnote"));
}

#[test]
fn tables_become_simple_tables() {
    let document = alice();
    let table = blocks(&document)
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Table(table) => Some(table),
            _ => None,
        })
        .expect("table");
    let cells: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| cell.paragraphs.iter().map(text).collect())
                .collect()
        })
        .collect();
    assert_eq!(cells, [["Size", "Cause"], ["Tall", "Cake"]]);
}

#[test]
fn spanned_and_short_rows_are_filled_to_one_width() {
    let document = read_book(&body(
        "<section><table><tr><td colspan=\"3\">wide</td></tr><tr><td>a</td></tr></table></section>",
    ));
    let widths: Vec<usize> = blocks(&document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Table(table) => Some(&table.rows),
            _ => None,
        })
        .flatten()
        .map(|row| row.cells.len())
        .collect();
    assert_eq!(widths, [3, 3]);
}

#[test]
fn spans_and_unsupported_formatting_are_reported() {
    let document = read_book(&body(
        "<section><p>H<sub>2</sub>O and <strikethrough>old</strikethrough></p><table><tr><td colspan=\"2\">wide</td></tr><tr><td>a</td><td>b</td></tr></table></section>",
    ));
    assert_eq!(paragraph_texts(&document), ["H2O and old"]);
    let constructs = diagnostic_constructs(&document);
    assert!(constructs.contains(&"text formatting"), "{constructs:?}");
    assert!(constructs.contains(&"table cell span"), "{constructs:?}");
}

#[test]
fn unsafe_link_targets_are_dropped_and_reported() {
    let document = read_book(&body(
        "<section><p><a l:href=\"javascript:alert(1)\">click</a> <a l:href=\"file:///etc/passwd\">file</a></p></section>",
    ));
    assert!(paragraphs(&document)
        .iter()
        .flat_map(|paragraph| &paragraph.runs)
        .all(|run| run.link.is_none()));
    assert!(diagnostic_constructs(&document).contains(&"link target"));
}

#[test]
fn a_body_without_text_is_refused() {
    let (code, message) = refusal(body("<section><empty-line/></section>"));
    assert_eq!(code, "unsupported-content");
    assert!(message.starts_with("fb2-content:"), "{message}");
}

#[test]
fn a_second_unnamed_body_is_read_as_notes() {
    let dir = TempDir::new().expect("tempdir");
    let path = write(
        dir.path(),
        book(
            "",
            "<body><section><p>main</p></section></body><body><section><p>note</p></section></body>",
            "",
        ),
    );
    let document = read_fb2(&path).expect("read").document;
    assert_eq!(paragraph_texts(&document), ["main", "note"]);
    assert!(diagnostic_constructs(&document).contains(&"footnote"));
}

#[test]
fn only_xml_whitespace_collapses_in_book_text() {
    let document = read_book(&body(
        "<section><p>  A\u{3000}\u{3000}<emphasis>B\u{2003}</emphasis>C&#x202F;D\u{a0}E \t\r\n F </p>\
         <p> \t\r\n </p><p>\u{3000}\u{2003}\u{202f}</p></section>",
    ));
    assert_eq!(
        paragraph_texts(&document),
        [
            "A\u{3000}\u{3000}B\u{2003}C\u{202f}D\u{a0}E F",
            "\u{3000}\u{2003}\u{202f}"
        ]
    );
}
