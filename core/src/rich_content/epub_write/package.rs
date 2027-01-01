use std::fmt::Write;

use crate::rich_content::html_write::{BookImage, XhtmlBook, XhtmlChapter};

pub(super) const STYLESHEET: &str = "\
body{line-height:1.6;margin:0 5%}\n\
h1,h2,h3,h4,h5,h6{line-height:1.25;page-break-after:avoid}\n\
p,li{white-space:pre-wrap}\n\
p{margin:0 0 1em}\n\
table{border-collapse:collapse;margin:0 0 1em}\n\
td,th{border:1px solid currentColor;padding:.25em .5em;vertical-align:top}\n\
th{text-align:start}\n\
code{font-family:monospace}\n\
img{max-width:100%;height:auto}\n\
hr.page-break{border:0;border-top:1px dashed currentColor;margin:2em 0}\n\
.center{text-align:center}\n\
.end{text-align:end}\n\
.justify{text-align:justify}\n\
.note{font-style:italic}\n";

const MODIFIED: &str = "2000-01-01T00:00:00Z";
const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

pub(super) struct ChapterRef {
    pub id: String,
    pub path: String,
    pub title: Option<String>,
}

impl ChapterRef {
    pub fn new(index: usize, chapter: &XhtmlChapter) -> Self {
        Self {
            id: format!("chapter-{:04}", index + 1),
            path: format!("chapter-{:04}.xhtml", index + 1),
            title: chapter
                .headings
                .iter()
                .map(|heading| heading.text.as_str())
                .find(|text| !text.is_empty())
                .map(str::to_owned),
        }
    }
}

pub(super) struct ImageRef {
    pub id: String,
    pub path: String,
    pub media_type: String,
}

impl ImageRef {
    pub fn new(index: usize, image: &BookImage) -> Self {
        Self {
            id: format!("image-{:04}", index + 1),
            path: image.path.clone(),
            media_type: image.media_type.clone(),
        }
    }
}

pub(super) struct Manifest<'a> {
    pub book: &'a XhtmlBook,
    pub chapters: &'a [ChapterRef],
    pub images: &'a [ImageRef],
    pub identifier: &'a str,
}

fn escape(value: &str) -> String {
    let mut output = String::new();
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            character => output.push(character),
        }
    }
    output
}

fn language(book: &XhtmlBook) -> &str {
    book.language.as_deref().unwrap_or("und")
}

fn direction(book: &XhtmlBook) -> &'static str {
    if book.right_to_left {
        "rtl"
    } else {
        "ltr"
    }
}

pub(super) fn container_xml() -> String {
    format!(
        "{XML_DECLARATION}<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n<rootfiles>\n<rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n</rootfiles>\n</container>\n"
    )
}

pub(super) fn chapter_xhtml(
    book: &XhtmlBook,
    chapter: &ChapterRef,
    source: &XhtmlChapter,
) -> String {
    let title = chapter.title.as_deref().unwrap_or(&book.title);
    format!(
        "{XML_DECLARATION}<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" lang=\"{lang}\" xml:lang=\"{lang}\" dir=\"{dir}\">\n<head>\n<meta charset=\"utf-8\"/>\n<title>{title}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n<body>\n{body}</body>\n</html>\n",
        lang = escape(language(book)),
        dir = direction(book),
        title = escape(title),
        body = source.body,
    )
}

struct NavEntry<'a> {
    level: u8,
    href: String,
    text: &'a str,
}

fn nav_entries<'a>(manifest: &Manifest<'a>) -> Vec<NavEntry<'a>> {
    let book = manifest.book;
    let mut entries = Vec::new();
    let first = book
        .chapters
        .iter()
        .flat_map(|chapter| &chapter.headings)
        .next();
    let opens_with_heading = book
        .chapters
        .first()
        .and_then(|chapter| chapter.headings.first())
        .is_some_and(|heading| heading.offset == 0);
    if let (Some(first), false) = (first, opens_with_heading) {
        entries.push(NavEntry {
            level: first.level,
            href: manifest.chapters[0].path.clone(),
            text: &book.title,
        });
    }
    for (chapter, source) in manifest.chapters.iter().zip(&book.chapters) {
        for heading in &source.headings {
            entries.push(NavEntry {
                level: heading.level,
                href: format!("{}#{}", chapter.path, heading.id),
                text: if heading.text.is_empty() {
                    &book.title
                } else {
                    &heading.text
                },
            });
        }
    }
    if entries.is_empty() {
        entries.push(NavEntry {
            level: 1,
            href: manifest.chapters[0].path.clone(),
            text: &book.title,
        });
    }
    entries
}

fn nav_depths(entries: &[NavEntry]) -> Vec<usize> {
    let mut levels: Vec<u8> = Vec::new();
    let mut depths = Vec::new();
    for entry in entries {
        while levels.last().is_some_and(|top| *top >= entry.level) {
            levels.pop();
        }
        depths.push(levels.len());
        levels.push(entry.level);
    }
    depths
}

fn nav_list(entries: &[NavEntry]) -> String {
    let mut output = String::new();
    let mut current: Option<usize> = None;
    for (entry, depth) in entries.iter().zip(nav_depths(entries)) {
        match current {
            Some(open) if depth <= open => {
                output.push_str("</li>\n");
                for _ in depth..open {
                    output.push_str("</ol>\n</li>\n");
                }
            }
            _ => output.push_str("<ol>\n"),
        }
        let _ = write!(
            output,
            "<li><a href=\"{}\">{}</a>",
            escape(&entry.href),
            escape(entry.text)
        );
        current = Some(depth);
    }
    output.push_str("</li>\n");
    for _ in 0..current.unwrap_or(0) {
        output.push_str("</ol>\n</li>\n");
    }
    output.push_str("</ol>\n");
    output
}

pub(super) fn nav_xhtml(manifest: &Manifest) -> String {
    let book = manifest.book;
    format!(
        "{XML_DECLARATION}<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{lang}\" xml:lang=\"{lang}\" dir=\"{dir}\">\n<head>\n<meta charset=\"utf-8\"/>\n<title>{title}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n<body>\n<nav epub:type=\"toc\" id=\"toc\">\n{list}</nav>\n</body>\n</html>\n",
        lang = escape(language(book)),
        dir = direction(book),
        title = escape(&book.title),
        list = nav_list(&nav_entries(manifest)),
    )
}

pub(super) fn ncx_xml(manifest: &Manifest) -> String {
    let book = manifest.book;
    let entries = nav_entries(manifest);
    let mut points = String::new();
    let mut open = 0;
    let mut deepest = 0;
    for (order, (entry, depth)) in (1..).zip(entries.iter().zip(nav_depths(&entries))) {
        for _ in depth..open {
            points.push_str("</navPoint>\n");
        }
        open = depth + 1;
        deepest = deepest.max(open);
        let _ = writeln!(
            points,
            "<navPoint id=\"nav-point-{order}\" playOrder=\"{order}\">\n<navLabel>\n<text>{}</text>\n</navLabel>\n<content src=\"{}\"/>",
            escape(entry.text),
            escape(&entry.href)
        );
    }
    for _ in 0..open {
        points.push_str("</navPoint>\n");
    }
    format!(
        "{XML_DECLARATION}<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\" xml:lang=\"{lang}\" dir=\"{dir}\">\n<head>\n<meta name=\"dtb:uid\" content=\"{uid}\"/>\n<meta name=\"dtb:depth\" content=\"{deepest}\"/>\n<meta name=\"dtb:totalPageCount\" content=\"0\"/>\n<meta name=\"dtb:maxPageNumber\" content=\"0\"/>\n</head>\n<docTitle>\n<text>{title}</text>\n</docTitle>\n<navMap>\n{points}</navMap>\n</ncx>\n",
        lang = escape(language(book)),
        dir = direction(book),
        uid = escape(manifest.identifier),
        title = escape(&book.title),
    )
}

pub(super) fn package_xml(manifest: &Manifest) -> String {
    let book = manifest.book;
    let lang = escape(language(book));
    let dir = direction(book);
    let mut xml = format!(
        "{XML_DECLARATION}<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"book-id\" xml:lang=\"{lang}\" dir=\"{dir}\">\n<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n"
    );
    let _ = writeln!(
        xml,
        "<dc:identifier id=\"book-id\">{}</dc:identifier>",
        escape(manifest.identifier)
    );
    let _ = writeln!(xml, "<dc:title>{}</dc:title>", escape(&book.title));
    let _ = writeln!(xml, "<dc:language>{lang}</dc:language>");
    for author in &book.authors {
        let _ = writeln!(xml, "<dc:creator>{}</dc:creator>", escape(author));
    }
    for subject in &book.subjects {
        let _ = writeln!(xml, "<dc:subject>{}</dc:subject>", escape(subject));
    }
    if let Some(description) = &book.description {
        let _ = writeln!(
            xml,
            "<dc:description>{}</dc:description>",
            escape(description)
        );
    }
    let _ = writeln!(
        xml,
        "<meta property=\"dcterms:modified\">{MODIFIED}</meta>\n</metadata>\n<manifest>"
    );
    xml.push_str(
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n<item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n<item id=\"style\" href=\"style.css\" media-type=\"text/css\"/>\n",
    );
    for chapter in manifest.chapters {
        let _ = writeln!(
            xml,
            "<item id=\"{}\" href=\"{}\" media-type=\"application/xhtml+xml\"/>",
            chapter.id, chapter.path
        );
    }
    for image in manifest.images {
        let _ = writeln!(
            xml,
            "<item id=\"{}\" href=\"{}\" media-type=\"{}\"/>",
            image.id, image.path, image.media_type
        );
    }
    xml.push_str("</manifest>\n");
    if book.right_to_left {
        xml.push_str("<spine toc=\"ncx\" page-progression-direction=\"rtl\">\n");
    } else {
        xml.push_str("<spine toc=\"ncx\">\n");
    }
    for chapter in manifest.chapters {
        let _ = writeln!(xml, "<itemref idref=\"{}\"/>", chapter.id);
    }
    xml.push_str("</spine>\n</package>\n");
    xml
}
