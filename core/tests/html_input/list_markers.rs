use super::support::{document, paragraphs};
use iqleb_core::rich_content::{read_docx, write_docx, write_markdown, Document};

const LISTS: &str = "<ol type=a><li>x</li><li value=26>x</li><li>x</li><li>x</li></ol>\
    <p>-</p><ol type=A start=3><li>x</li></ol>\
    <p>-</p><ol type=i start=8><li>x</li><li>x<ol type=I><li>x</li></ol></li><li>x</li></ol>\
    <p>-</p><ol type=1><li>x</li><li type=a>x</li><li>x</li></ol>";
const MARKERS: [&str; 12] = [
    "a.", "z.", "aa.", "ab.", "C.", "viii.", "ix.", "I.", "x.", "1.", "b.", "3.",
];

fn markers(document: &Document) -> Vec<String> {
    paragraphs(document)
        .into_iter()
        .filter_map(|paragraph| paragraph.list.as_ref().map(|item| item.marker.clone()))
        .collect()
}

#[test]
fn letter_and_roman_types_give_the_markers_a_browser_shows() {
    assert_eq!(markers(&document(LISTS)), MARKERS);
}

#[test]
fn numbers_without_a_letter_or_an_unknown_type_stay_digits() {
    let html = "<ol type=a start=0><li>x</li><li>x</li></ol><p>-</p>\
        <ol type=i start=4000><li>x</li></ol><p>-</p><ol type=square><li>x</li></ol>";
    assert_eq!(markers(&document(html)), ["0.", "a.", "4000.", "1."]);
}

#[test]
fn letter_and_roman_markers_reach_the_docx_file() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("list.docx");
    write_docx(&document(LISTS), &output).unwrap();
    assert_eq!(markers(&read_docx(&output).unwrap().document), MARKERS);
}

#[test]
fn markdown_output_reports_changed_markers_and_only_those() {
    let changed = |html: &str| {
        write_markdown(&document(html))
            .unwrap()
            .diagnostics
            .into_iter()
            .filter(|diagnostic| diagnostic.construct == "list marker")
            .count()
    };
    assert_eq!(changed("<ol type=a><li>one</li><li>two</li></ol>"), 1);
    assert_eq!(
        changed("<ol start=4><li>one</li></ol><ul><li>x</li></ul>"),
        0
    );
}
