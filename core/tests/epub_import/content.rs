use super::support::*;
use iqleb_core::rich_content::{DocumentBlock, HeadingLevel};

#[test]
fn emphasis_code_and_whitespace_collapse() {
    let document = read_book(&[
        "<p>  one   <em>two</em>\n<strong>three</strong> <code>four  x</code> <u>five</u>  </p>",
    ]);
    let paragraph = paragraphs(&document)[0];
    assert_eq!(text(paragraph), "one two three four x five");
    let styles: Vec<_> = paragraph
        .runs
        .iter()
        .map(|run| {
            (
                run.style.bold,
                run.style.italic,
                run.style.underline,
                run.style.name.clone(),
            )
        })
        .collect();
    assert_eq!(
        styles,
        [
            (false, false, false, None),
            (false, true, false, None),
            (false, false, false, None),
            (true, false, false, None),
            (false, false, false, None),
            (false, false, false, Some("code".into())),
            (false, false, false, None),
            (false, false, true, None),
        ]
    );
}

#[test]
fn named_xhtml_entities_decode_in_text_and_attributes() {
    let document = read_book(&[
        "<p title=\"a&nbsp;b\">caf&eacute;&nbsp;&mdash; &#x41;&#66; &amp; &lt;tag&gt;</p>",
    ]);
    assert_eq!(
        paragraph_texts(&document),
        ["caf\u{e9}\u{a0}\u{2014} AB & <tag>"]
    );
}

#[test]
fn lists_keep_levels_numbers_and_markers() {
    let document = read_book(&[
        "<ul><li>a<ul><li>b</li></ul></li><li>c</li></ul><ol start=\"3\"><li><p>x</p><p>y</p></li><li>z</li></ol>",
    ]);
    let items: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| {
            (
                text(paragraph),
                paragraph
                    .list
                    .as_ref()
                    .map(|item| (item.level, item.number, item.marker.clone())),
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            ("a".into(), Some((0, None, "•".into()))),
            ("b".into(), Some((1, None, "o".into()))),
            ("c".into(), Some((0, None, "•".into()))),
            ("x".into(), Some((0, Some(3), "3.".into()))),
            ("y".into(), None),
            ("z".into(), Some((0, Some(4), "4.".into()))),
        ]
    );
}

#[test]
fn tables_become_simple_tables_with_padded_rows() {
    let document = read_book(&[
        "<table><tr><th>H1</th><th>H2</th></tr><tr><td colspan=\"2\">wide</td></tr><tr><td>a</td></tr></table>",
    ]);
    let table = tables(&document)[0];
    let rows: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| {
                    cell.paragraphs
                        .iter()
                        .map(text)
                        .collect::<Vec<_>>()
                        .join("|")
                })
                .collect()
        })
        .collect();
    assert_eq!(
        rows,
        [["H1", "H2"], ["wide", ""], ["a", ""]]
            .map(|row| row.map(String::from).to_vec())
            .to_vec()
    );
    assert!(diagnostic_constructs(&document).contains(&"table cell span"));
}

#[test]
fn a_footer_written_before_the_body_follows_the_body_rows() {
    let document = read_book(&[
        "<table><thead><tr><th>Item</th></tr></thead><tfoot><tr><td>Total</td></tr></tfoot><tbody><tr><td>a</td></tr><tr><td>b</td></tr></tbody></table>",
        "<table><tr><td>next</td></tr></table>",
    ]);
    let columns: Vec<Vec<String>> = tables(&document)
        .iter()
        .map(|table| {
            table
                .rows
                .iter()
                .map(|row| text(&row.cells[0].paragraphs[0]))
                .collect()
        })
        .collect();
    assert_eq!(columns, [vec!["Item", "a", "b", "Total"], vec!["next"]]);
}

#[test]
fn malformed_footers_keep_every_cell_and_loose_text() {
    let document = read_book(&[
        "<table><td>x</td>a<tfoot>b<td>Total</td>c</tfoot>d<td>y</td></table>",
        "<table><tr><td>c</td><td>a<tfoot>b</tfoot></td></tr></table>",
    ]);
    let rows: Vec<Vec<Vec<String>>> = tables(&document)
        .iter()
        .flat_map(|table| &table.rows)
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| cell.paragraphs.iter().map(text).collect())
                .collect()
        })
        .collect();
    assert_eq!(
        rows,
        [
            vec![vec!["x"]],
            vec![vec!["y"]],
            vec![vec!["Total"]],
            vec![vec!["c"], vec!["a", "b"]],
        ]
    );
    assert_eq!(paragraph_texts(&document), ["a", "b", "c", "d"]);
}

#[test]
fn a_footer_inside_a_footer_keeps_the_written_order() {
    let document = read_book(&[
        "<table><tfoot><tr><td>A</td></tr><tfoot><tr><td>B</td></tr></tfoot><tr><td>C</td></tr></tfoot><tr><td>row</td></tr></table>",
    ]);
    let column: Vec<String> = tables(&document)[0]
        .rows
        .iter()
        .map(|row| text(&row.cells[0].paragraphs[0]))
        .collect();
    assert_eq!(column, ["row", "A", "B", "C"]);
}

#[test]
fn every_footer_of_a_table_follows_the_body_rows_in_written_order() {
    let document = read_book(&[
        "<table><tfoot><tr><td>A</td></tr></tfoot><tr><td>1</td></tr><tfoot><tr><td>B</td></tr></tfoot><tr><td>2</td></tr></table>",
    ]);
    let column: Vec<String> = tables(&document)[0]
        .rows
        .iter()
        .map(|row| text(&row.cells[0].paragraphs[0]))
        .collect();
    assert_eq!(column, ["1", "2", "A", "B"]);
}

#[test]
fn an_image_in_a_cell_is_noted_and_an_image_between_cells_is_kept() {
    let mut entries =
        book(&["<table><tr><td>a<img src=\"a.png\"/></td><img src=\"a.png\"/></tr></table>"]);
    entries.push(entry("OEBPS/a.png", PNG));
    let document = read_entries(&entries).expect("read");
    let images = blocks(&document)
        .iter()
        .filter(|block| matches!(block, DocumentBlock::Image(_)))
        .count();
    assert_eq!(images, 1);
    assert!(diagnostic_constructs(&document).contains(&"image in table cell"));
}

#[test]
fn nested_tables_flatten_into_the_cell_with_a_note() {
    let document = read_book(&[
        "<table><tr><td>outer<table><tr><td>inner</td></tr></table></td></tr></table>",
    ]);
    let table = tables(&document)[0];
    let cell: Vec<_> = table.rows[0].cells[0].paragraphs.iter().map(text).collect();
    assert_eq!(cell, ["outer", "inner"]);
    assert!(diagnostic_constructs(&document).contains(&"nested table"));
}

#[test]
fn pre_keeps_line_breaks_and_block_quotes_are_noted() {
    let document = read_book(&[
        "<pre>line one\n  line two</pre><blockquote><p>quoted</p></blockquote><p>a<br/>b</p>",
    ]);
    let texts = paragraph_texts(&document);
    assert_eq!(texts, ["line one\n  line two", "quoted", "a\nb"]);
    assert_eq!(
        paragraphs(&document)[0].runs[0].style.name.as_deref(),
        Some("code")
    );
    assert!(diagnostic_constructs(&document).contains(&"block quote"));
}

#[test]
fn external_links_stay_inert_and_internal_anchors_become_text() {
    let document = read_book(&[
        "<p><a href=\"https://example.org/x\" title=\"T\">web</a> <a href=\"mailto:a@b.org\">mail</a> <a href=\"#note1\">1</a> <a href=\"ch2.xhtml#top\">next</a> <a href=\"javascript:alert(1)\">bad</a></p>",
    ]);
    let paragraph = paragraphs(&document)[0];
    assert_eq!(text(paragraph), "web mail 1 next bad");
    let links: Vec<_> = paragraph
        .runs
        .iter()
        .filter_map(|run| run.link.as_ref().map(|link| link.target.clone()))
        .collect();
    assert_eq!(links, ["https://example.org/x", "mailto:a@b.org"]);
    assert!(diagnostic_constructs(&document).contains(&"link target"));
}

#[test]
fn footnotes_are_plain_text_in_document_order() {
    let document = read_book(&[
        "<p>Claim<a epub:type=\"noteref\" href=\"#n1\"><sup>1</sup></a>.</p><aside epub:type=\"footnote\" id=\"n1\"><p>1. The note.</p></aside>",
    ]);
    assert_eq!(paragraph_texts(&document), ["Claim1.", "1. The note."]);
}

#[test]
fn png_and_jpeg_images_embed_once_and_other_formats_are_counted() {
    let mut entries = book(&[
        "<p>before</p><img src=\"img/a.png\" alt=\"A\"/><img src=\"img/a.png\"/><img src=\"img/b.gif\"/><img src=\"img/missing.png\"/><img src=\"https://example.org/r.png\"/><p>after</p>",
    ]);
    entries.push(entry("OEBPS/img/a.png", PNG));
    entries.push(entry("OEBPS/img/b.gif", b"GIF89a"));
    let document = read_entries(&entries).expect("read");
    assert_eq!(document.media.len(), 1);
    let images: Vec<_> = blocks(&document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Image(image) => Some((image.media.0.clone(), image.alt_text.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        images,
        [
            ("epub-image-1".into(), Some("A".into())),
            ("epub-image-1".into(), None)
        ]
    );
    let constructs = diagnostic_constructs(&document);
    for expected in ["image format", "missing image", "remote image"] {
        assert!(constructs.contains(&expected), "{expected}");
    }
    assert_eq!(paragraph_texts(&document), ["before", "after"]);
}

#[test]
fn embedded_images_carry_a_bounded_display_size() {
    let mut entries = book(&["<img src=\"a.png\"/>"]);
    entries.push(entry("OEBPS/a.png", PNG));
    let document = read_entries(&entries).expect("read");
    let size = blocks(&document)
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Image(image) => image.size,
            _ => None,
        })
        .expect("image size");
    assert_eq!((size.width_emu, size.height_emu), (9_525, 9_525));
}

#[test]
fn heading_levels_reach_every_paragraph() {
    let document = read_book(&["<h2><div><em>in</em></div>after</h2><p>body</p>"]);
    let headings: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| (text(paragraph), paragraph.style.heading))
        .collect();
    assert_eq!(
        headings,
        [
            ("in".to_owned(), Some(HeadingLevel::Level2)),
            ("after".to_owned(), Some(HeadingLevel::Level2)),
            ("body".to_owned(), None),
        ]
    );
}

#[test]
fn runs_carry_their_own_link() {
    let document = read_book(&[
        "<p><a href=\"https://a.org\">a<a href=\"https://b.org\">b</a>c</a><a href=\"https://a.org\">d</a>e</p>",
    ]);
    let runs: Vec<_> = paragraphs(&document)[0]
        .runs
        .iter()
        .map(|run| {
            let target = run.link.as_ref().map(|link| link.target.as_str());
            (run.text.as_str(), target)
        })
        .collect();
    assert_eq!(
        runs,
        [
            ("a", Some("https://a.org")),
            ("b", Some("https://b.org")),
            ("cd", Some("https://a.org")),
            ("e", None),
        ]
    );
}
