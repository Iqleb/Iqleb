use super::support::*;
use iqleb_core::rich_content::{Document, DocumentBlock, HeadingLevel};

type Entry = (usize, String, String);

fn nav_outline(nav: &str) -> Vec<Entry> {
    let mut depth = 0;
    let mut entries = Vec::new();
    for tag in nav.split('<') {
        if tag.starts_with("ol>") {
            depth += 1;
        } else if tag.starts_with("/ol>") {
            depth -= 1;
        } else if let Some(link) = tag.strip_prefix("a href=\"") {
            let (href, text) = link.split_once("\">").expect("a link");
            entries.push((depth, text.to_owned(), href.to_owned()));
        }
    }
    entries
}

fn ncx_outline(ncx: &str) -> Vec<Entry> {
    let mut depth = 0;
    let mut label = None;
    let mut entries = Vec::new();
    for tag in ncx.split('<') {
        if tag.starts_with("navPoint ") {
            depth += 1;
        } else if tag.starts_with("/navPoint>") {
            depth -= 1;
        } else if let Some(text) = tag.strip_prefix("text>") {
            label = Some(text.to_owned());
        } else if let Some(content) = tag.strip_prefix("content src=\"") {
            let (src, _) = content.split_once('"').expect("a source");
            entries.push((depth, label.take().expect("a label"), src.to_owned()));
        }
    }
    assert_eq!(depth, 0, "{ncx}");
    entries
}

fn checked_outline(document: &Document) -> Vec<(usize, String, String)> {
    let mut package = build(document);
    let ncx = package.text("OEBPS/toc.ncx");
    assert_well_formed_xml("toc.ncx", &ncx);
    let outline = ncx_outline(&ncx);
    assert_eq!(outline, nav_outline(&package.text("OEBPS/nav.xhtml")));
    let order: Vec<String> = (1..=outline.len()).map(|n| n.to_string()).collect();
    assert_eq!(attribute_values(&ncx, "playOrder"), order, "{ncx}");
    let mut ids = attribute_values(&ncx, "id");
    assert_eq!(ids.len(), outline.len(), "{ncx}");
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), outline.len(), "{ncx}");
    let deepest = outline.iter().map(|entry| entry.0).max().unwrap();
    assert!(
        ncx.contains(&format!("<meta name=\"dtb:depth\" content=\"{deepest}\"/>")),
        "{ncx}"
    );
    outline
}

fn shape(blocks: Vec<DocumentBlock>) -> Vec<(usize, String)> {
    checked_outline(&document_of(blocks))
        .into_iter()
        .map(|(depth, label, _)| (depth, label))
        .collect()
}

fn entries(expected: &[(usize, &str)]) -> Vec<(usize, String)> {
    expected
        .iter()
        .map(|(depth, label)| (*depth, (*label).to_owned()))
        .collect()
}

#[test]
fn the_ncx_is_in_the_manifest_and_named_by_the_spine_but_not_read_in_it() {
    let mut package = build(&document_of(vec![heading(HeadingLevel::Level1, "One")]));
    assert!(package.names.contains(&"OEBPS/toc.ncx".to_owned()));
    let opf = package.text("OEBPS/content.opf");
    assert!(
        opf.contains("<item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>"),
        "{opf}"
    );
    assert!(opf.contains("<spine toc=\"ncx\">"), "{opf}");
    assert_eq!(attribute_values(&opf, "idref"), ["chapter-0001"]);
    assert!(!opf.contains("<guide"), "{opf}");
}

#[test]
fn nested_headings_nest_as_in_the_navigation_document() {
    let shape = shape(vec![
        heading(HeadingLevel::Level1, "One"),
        heading(HeadingLevel::Level2, "One point one"),
        heading(HeadingLevel::Level3, "Deep"),
        heading(HeadingLevel::Level2, "One point two"),
        heading(HeadingLevel::Level1, "Two"),
    ]);
    assert_eq!(
        shape,
        entries(&[
            (1, "One"),
            (2, "One point one"),
            (3, "Deep"),
            (2, "One point two"),
            (1, "Two"),
        ])
    );
}

#[test]
fn a_skipped_heading_level_nests_one_step() {
    let shape = shape(vec![
        heading(HeadingLevel::Level1, "One"),
        heading(HeadingLevel::Level4, "Fourth"),
        heading(HeadingLevel::Level2, "Second"),
    ]);
    assert_eq!(shape, entries(&[(1, "One"), (2, "Fourth"), (2, "Second")]));
}

#[test]
fn text_before_the_first_heading_has_its_own_entry() {
    let outline = checked_outline(&document_of(vec![
        paragraph("preface"),
        heading(HeadingLevel::Level1, "One"),
    ]));
    let targets: Vec<&str> = outline.iter().map(|entry| entry.2.as_str()).collect();
    assert_eq!(targets, ["chapter-0001.xhtml", "chapter-0002.xhtml#h1"]);
}

#[test]
fn a_document_without_headings_has_one_flat_entry() {
    let outline = checked_outline(&document_of(vec![paragraph("one")]));
    assert_eq!(
        outline,
        [(1, "fallback".to_owned(), "chapter-0001.xhtml".to_owned())]
    );
}

#[test]
fn the_head_names_the_book_identifier_and_no_pages() {
    let mut document = document_of(vec![right_to_left("שלום עולם")]);
    document.metadata.language = Some("he".to_owned());
    let mut package = build(&document);
    let ncx = package.text("OEBPS/toc.ncx");
    assert!(
        ncx.starts_with(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\" xml:lang=\"he\" dir=\"rtl\">\n"
        ),
        "{ncx}"
    );
    let opf = package.text("OEBPS/content.opf");
    let identifier = opf
        .split("<dc:identifier id=\"book-id\">")
        .nth(1)
        .and_then(|rest| rest.split('<').next())
        .unwrap();
    for (name, content) in [
        ("dtb:uid", identifier),
        ("dtb:depth", "1"),
        ("dtb:totalPageCount", "0"),
        ("dtb:maxPageNumber", "0"),
    ] {
        assert!(
            ncx.contains(&format!("<meta name=\"{name}\" content=\"{content}\"/>")),
            "{ncx}"
        );
    }
    assert!(opf.contains("<spine toc=\"ncx\" page-progression-direction=\"rtl\">"));
}

#[test]
fn titles_and_headings_are_escaped() {
    let mut document = document_of(vec![heading(HeadingLevel::Level1, "<a> & \"b\" 'c'")]);
    document.metadata.title = Some("Q&A <\"1\">".to_owned());
    let outline = checked_outline(&document);
    assert_eq!(outline[0].1, "&lt;a&gt; &amp; &quot;b&quot; &#39;c&#39;");
    let ncx = build(&document).text("OEBPS/toc.ncx");
    assert!(
        ncx.contains("<docTitle>\n<text>Q&amp;A &lt;&quot;1&quot;&gt;</text>\n</docTitle>"),
        "{ncx}"
    );
}
