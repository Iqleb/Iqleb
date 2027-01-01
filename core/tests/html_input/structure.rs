use super::support::{blocks, document, paragraphs, text, texts};
use iqleb_core::rich_content::{DocumentBlock, HeadingLevel, TextDirection};

#[test]
fn headings_paragraphs_and_inline_emphasis_keep_reading_order() {
    let doc = document(
        "<!doctype html><html lang=en><head><title> The  Title </title>\
         <meta name=author content='A. Writer'><meta name=description content=Summary>\
         <meta name=keywords content='one, two'></head>\
         <body><h1>Head</h1><p>Plain <b>bold</b> <i>italic</i> <u>under</u> <code>code</code></p>\
         <h2>Sub</h2><p>Last</p></body></html>",
    );
    assert_eq!(doc.metadata.title.as_deref(), Some("The Title"));
    assert_eq!(doc.metadata.authors, ["A. Writer"]);
    assert_eq!(doc.metadata.description.as_deref(), Some("Summary"));
    assert_eq!(doc.metadata.keywords, ["one", "two"]);
    assert_eq!(doc.metadata.language.as_deref(), Some("en"));
    assert_eq!(
        texts(&doc),
        ["Head", "Plain bold italic under code", "Sub", "Last"]
    );
    let paragraphs = paragraphs(&doc);
    assert_eq!(paragraphs[0].style.heading, Some(HeadingLevel::Level1));
    assert_eq!(paragraphs[2].style.heading, Some(HeadingLevel::Level2));
    let runs = &paragraphs[1].runs;
    assert_eq!(runs.len(), 8);
    assert!(runs[1].style.bold && runs[1].text == "bold");
    assert!(runs[3].style.italic);
    assert!(runs[5].style.underline);
    assert_eq!(runs[7].style.name.as_deref(), Some("code"));
}

#[test]
fn whitespace_collapses_and_line_breaks_stay_inside_the_paragraph() {
    let doc = document("<p>  one \n\t two<br>three   <br> four  </p>");
    assert_eq!(texts(&doc), ["one two\nthree \nfour"]);
}

#[test]
fn preformatted_text_keeps_whitespace_as_code() {
    let doc = document("<pre>\nline  1\n  line 2\n</pre>");
    let paragraphs = paragraphs(&doc);
    assert_eq!(text(paragraphs[0]), "line  1\n  line 2");
    assert_eq!(paragraphs[0].runs[0].style.name.as_deref(), Some("code"));
}

#[test]
fn lists_carry_levels_markers_and_numbers() {
    let doc = document(
        "<ul><li>a<ul><li>b</li></ul></li></ul><ol start=3><li>c</li><li value=9>d</li><li>e</li></ol>",
    );
    let items: Vec<_> = paragraphs(&doc)
        .into_iter()
        .map(|p| {
            let item = p.list.as_ref().expect("list item");
            (text(p), item.level, item.number, item.marker.clone())
        })
        .collect();
    assert_eq!(
        items,
        [
            ("a".into(), 0, None, "•".into()),
            ("b".into(), 1, None, "o".into()),
            ("c".into(), 0, Some(3), "3.".into()),
            ("d".into(), 0, Some(9), "9.".into()),
            ("e".into(), 0, Some(10), "10.".into()),
        ]
    );
}

#[test]
fn block_quotes_definition_lists_and_landmarks_keep_their_text() {
    let doc = document(
        "<nav>Menu</nav><header>Top</header><blockquote><p>Quoted</p></blockquote>\
         <dl><dt>Term</dt><dd>Meaning</dd></dl><aside>Side</aside><footer>Bottom</footer>",
    );
    assert_eq!(
        texts(&doc),
        ["Menu", "Top", "Quoted", "Term", "Meaning", "Side", "Bottom"]
    );
    assert!(paragraphs(&doc)[3].runs[0].style.bold);
}

#[test]
fn malformed_markup_parses_like_a_browser() {
    let doc = document("<p>one<p>two<b>bold<i>both</b>italic</i><table><tr><td>cell</table>tail");
    let texts = texts(&doc);
    assert_eq!(texts[0], "one");
    assert_eq!(texts[1], "twoboldbothitalic");
    assert!(blocks(&doc)
        .iter()
        .any(|block| matches!(block, DocumentBlock::Table(_))));
    assert_eq!(texts.last().map(String::as_str), Some("tail"));
}

#[test]
fn dir_attributes_set_paragraph_direction() {
    let doc = document(
        "<div dir=rtl><p>مرحبا بالعالم</p><p dir=ltr>left</p></div><p>שלום עולם</p><p>plain</p>",
    );
    let directions: Vec<_> = paragraphs(&doc)
        .into_iter()
        .map(|p| p.style.direction)
        .collect();
    assert_eq!(
        directions,
        [
            TextDirection::RightToLeft,
            TextDirection::LeftToRight,
            TextDirection::RightToLeft,
            TextDirection::LeftToRight,
        ]
    );
}
