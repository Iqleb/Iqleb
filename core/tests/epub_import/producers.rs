use super::support::*;
use iqleb_core::rich_content::{DocumentBlock, HeadingLevel, TextDirection};

const JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x01, 0x00, 0x01, 0x03, 0x01, 0x22, 0x00, 0x02,
    0x11, 0x01, 0x03, 0x11, 0x01, 0xff, 0xd9,
];

const NCX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE ncx PUBLIC "-//NISO//DTD ncx 2005-1//EN" "http://www.daisy.org/z3986/2005/ncx-2005-1.dtd">
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/><docTitle><text>t</text></docTitle><navMap><navPoint id="n1" playOrder="1"><navLabel><text>One</text></navLabel><content src="ch1.xhtml"/></navPoint></navMap></ncx>"#;

fn chapter_opf(version: &str, metadata: &str, extra_manifest: &str, spine: &str) -> String {
    opf(
        version,
        metadata,
        &format!(
            "<item id=\"c1\" href=\"ch1.xhtml\" media-type=\"application/xhtml+xml\"/>{extra_manifest}"
        ),
        spine,
    )
}

#[test]
fn a_project_gutenberg_style_epub_2_converts_with_entities_and_headings() {
    let opf = chapter_opf(
        "2.0",
        "<dc:title>Alice's Adventures in Wonderland</dc:title><dc:creator>Lewis Carroll</dc:creator><dc:language>en</dc:language>",
        "<item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/><item id=\"css\" href=\"pgepub.css\" media-type=\"text/css\"/>",
        "<spine toc=\"ncx\"><itemref idref=\"c1\"/></spine>",
    );
    let entries = vec![
        entry("META-INF/container.xml", CONTAINER),
        entry("OEBPS/content.opf", opf),
        entry("OEBPS/toc.ncx", NCX),
        entry("OEBPS/pgepub.css", "p { margin: 0 }"),
        entry(
            "OEBPS/ch1.xhtml",
            include_str!("../fixtures/epub/gutenberg-chapter.xhtml"),
        ),
    ];
    let document = read_entries(&entries).expect("read");
    let texts = paragraph_texts(&document);
    assert_eq!(texts[0], "CHAPTER I.\nDown the Rabbit-Hole");
    assert!(texts[1].starts_with("Alice was beginning to get very tired"));
    assert!(texts[1].contains("\u{201c}and what is the use of a book,\u{201d}"));
    assert_eq!(
        texts[3],
        "\u{a0}\u{a0}\u{a0}*\u{a0}\u{a0}\u{a0}*\u{a0}\u{a0}\u{a0}*"
    );
    assert_eq!(texts[4], "There was nothing so very remarkable in that.");
    assert_eq!(
        paragraphs(&document)[0].style.heading,
        Some(HeadingLevel::Level2)
    );
    assert_eq!(
        document.metadata.title.as_deref(),
        Some("Alice's Adventures in Wonderland")
    );
    assert!(diagnostic_constructs(&document).contains(&"styles"));
}

#[test]
fn a_calibre_made_epub_reads_split_files_tables_lists_and_an_svg_cover() {
    let container = CONTAINER.replace("OEBPS/content.opf", "content.opf");
    let opf = opf(
        "2.0",
        "<dc:title>The Time Machine</dc:title><dc:creator>H. G. Wells</dc:creator><dc:language>eng</dc:language><meta name=\"calibre:timestamp\" content=\"2024-01-01T00:00:00+00:00\"/><meta name=\"cover\" content=\"cover\"/>",
        "<item id=\"cover\" href=\"cover.jpeg\" media-type=\"image/jpeg\"/><item id=\"titlepage\" href=\"titlepage.xhtml\" media-type=\"application/xhtml+xml\"/><item id=\"id1\" href=\"index_split_000.html\" media-type=\"application/xhtml+xml\"/><item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>",
        "<spine toc=\"ncx\"><itemref idref=\"titlepage\"/><itemref idref=\"id1\"/></spine>",
    );
    let entries = vec![
        entry("META-INF/container.xml", container),
        entry("content.opf", opf),
        entry("toc.ncx", NCX.replace("ch1.xhtml", "index_split_000.html")),
        entry("cover.jpeg", JPEG),
        entry(
            "titlepage.xhtml",
            include_str!("../fixtures/epub/calibre-titlepage.xhtml"),
        ),
        entry(
            "index_split_000.html",
            include_str!("../fixtures/epub/calibre-split.html"),
        ),
    ];
    let document = read_entries(&entries).expect("read");
    let items: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| {
            (
                text(paragraph),
                paragraph.style.heading.is_some(),
                paragraph.list.is_some(),
            )
        })
        .collect();
    assert_eq!(items[0], ("I. Introduction".into(), true, false));
    assert_eq!(
        items[2],
        ("His grey eyes shone and twinkled".into(), false, true)
    );
    let table = tables(&document)[0];
    assert_eq!(table.rows.len(), 2);
    assert_eq!(text(&table.rows[1].cells[0].paragraphs[0]), "802701");
    let constructs = diagnostic_constructs(&document);
    assert!(constructs.contains(&"svg"));
    assert!(!blocks(&document)
        .iter()
        .any(|block| matches!(block, DocumentBlock::PageBreak)));
}

#[test]
fn an_apple_books_export_keeps_images_figures_lists_and_links() {
    let opf = opf(
        "3.0",
        "<dc:title>Field Notes</dc:title><dc:creator>Sam Rivera</dc:creator><dc:language>en-US</dc:language><meta property=\"rendition:layout\">reflowable</meta><meta property=\"rendition:orientation\">auto</meta>",
        "<item id=\"nav\" href=\"Text/nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/><item id=\"ch\" href=\"Text/chapter1.xhtml\" media-type=\"application/xhtml+xml\"/><item id=\"fig\" href=\"Images/figure1.png\" media-type=\"image/png\"/>",
        "<spine><itemref idref=\"ch\"/></spine>",
    );
    let entries = vec![
        entry("META-INF/container.xml", CONTAINER),
        entry(
            "META-INF/com.apple.ibooks.display-options.xml",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><display_options><platform name=\"*\"><option name=\"specified-fonts\">true</option><option name=\"fixed-layout\">false</option></platform></display_options>",
        ),
        entry("OEBPS/content.opf", opf),
        entry(
            "OEBPS/Text/nav.xhtml",
            xhtml("<nav epub:type=\"toc\"><ol><li><a href=\"chapter1.xhtml\">Field Notes</a></li></ol></nav>"),
        ),
        entry(
            "OEBPS/Text/chapter1.xhtml",
            include_str!("../fixtures/epub/apple-chapter.xhtml"),
        ),
        entry("OEBPS/Images/figure1.png", PNG),
        entry("__MACOSX/OEBPS/Images/._figure1.png", b"fork"),
        entry("__MACOSX/OEBPS/Text/._chapter1.xhtml", b"\x00\x05\x16\x07"),
    ];
    let document = read_entries(&entries).expect("read");
    assert_eq!(document.metadata.language.as_deref(), Some("en-US"));
    let texts = paragraph_texts(&document);
    assert_eq!(texts[0], "Field Notes");
    assert_eq!(
        texts[1],
        "Notes from the first season, exported from Pages."
    );
    assert_eq!(texts[2], "Figure 1. The site.");
    assert_eq!(&texts[3..6], ["Arrive", "Survey", "Record"]);
    assert_eq!(texts[6], "See the archive for more.");
    assert_eq!(document.media.len(), 1);
    let order: Vec<_> = blocks(&document)
        .iter()
        .map(|block| matches!(block, DocumentBlock::Image(_)))
        .collect();
    assert_eq!(&order[..4], [false, false, true, false]);
}

#[test]
fn an_arabic_epub_keeps_text_direction_headings_and_lists() {
    let opf = chapter_opf(
        "3.0",
        "<dc:title>الفصل الأول</dc:title><dc:creator>كاتب</dc:creator><dc:language>ar</dc:language>",
        "",
        "<spine page-progression-direction=\"rtl\"><itemref idref=\"c1\"/></spine>",
    );
    let entries = vec![
        entry("META-INF/container.xml", CONTAINER),
        entry("OEBPS/content.opf", opf),
        entry(
            "OEBPS/ch1.xhtml",
            include_str!("../fixtures/epub/arabic-chapter.xhtml"),
        ),
    ];
    let document = read_entries(&entries).expect("read");
    let paragraphs = paragraphs(&document);
    assert_eq!(text(paragraphs[0]), "الفصل الأول");
    assert_eq!(paragraphs[0].style.heading, Some(HeadingLevel::Level1));
    assert!(text(paragraphs[1]).starts_with("كان يا ما كان"));
    assert_eq!(
        text(paragraphs[2]),
        "١٢٣ — الرقم في بداية الفقرة، وفيها كلمة English في الوسط."
    );
    for paragraph in &paragraphs {
        assert_eq!(paragraph.style.direction, TextDirection::RightToLeft);
    }
    assert_eq!(text(paragraphs[3]), "العنصر الأول");
    assert_eq!(document.metadata.language.as_deref(), Some("ar"));
}
