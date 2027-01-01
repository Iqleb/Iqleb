use super::support::{converted_with_report as converted, file};
use std::io::Write;
use std::path::{Path, PathBuf};

use iqleb_core::{inspect, InputFormat, Inspection, OutputFormat};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

fn described(input: &Path, format: InputFormat) -> Inspection {
    let info = inspect(input, None).expect("inspect");
    assert_eq!(info.format, format);
    info
}

#[derive(Debug, PartialEq, Eq)]
struct Outline {
    headings: usize,
    tables: usize,
    links: usize,
}

fn reported(input: &Path, format: InputFormat) -> Outline {
    let document = described(input, format).document.expect("document");
    Outline {
        headings: document.headings,
        tables: document.tables,
        links: document.hyperlinks,
    }
}

fn in_html(path: &Path) -> Outline {
    let html = std::fs::read_to_string(path).expect("read HTML");
    let body = &html[html.find("<body").expect("body")..];
    Outline {
        headings: (1..=6)
            .map(|level| {
                body.matches(&format!("<h{level}>")).count()
                    + body.matches(&format!("<h{level} ")).count()
            })
            .sum(),
        tables: body.matches("<table").count(),
        links: body.matches("<a href=").count(),
    }
}

fn in_markdown(path: &Path) -> Outline {
    let text = std::fs::read_to_string(path).expect("read Markdown");
    Outline {
        headings: text.lines().filter(|line| line.starts_with('#')).count(),
        tables: text
            .lines()
            .filter(|line| line.starts_with("| ---"))
            .count(),
        links: text.matches("](<https://").count() + text.matches("](https://").count(),
    }
}

const MARKDOWN: &str = "# One\n\nSee [here](https://example.com/a) and [there](https://example.com/b).\n\n## Two\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\n### Three\n\n- item\n\n| c |\n| --- |\n| 3 |\n";

const EXPECTED: Outline = Outline {
    headings: 3,
    tables: 2,
    links: 2,
};

#[test]
fn markdown_outline_matches_every_output() {
    let (_dir, input) = file("a.md", MARKDOWN.as_bytes());
    assert_eq!(reported(&input, InputFormat::Markdown), EXPECTED);
    let (_html_dir, html, _) = converted(&input, OutputFormat::Html);
    assert_eq!(in_html(&html), EXPECTED);
    for (to, format) in [
        (OutputFormat::Docx, InputFormat::Docx),
        (OutputFormat::Odt, InputFormat::Odt),
        (OutputFormat::Epub, InputFormat::Epub),
    ] {
        let (_out, output, _) = converted(&input, to);
        assert_eq!(reported(&output, format), EXPECTED, "{to:?}");
    }
}

#[test]
fn html_outline_matches_markdown_and_docx_outputs() {
    let (_dir, input) = file(
        "a.html",
        b"<html><head><title>t</title></head><body><h1>One</h1><p><a href=\"https://example.com/a\">a</a> <a href=\"https://example.com/b\">b</a></p><h2>Two</h2><table><tr><th>a</th></tr><tr><td>1</td></tr></table><h3>Three</h3><table><tr><th>c</th></tr><tr><td>3</td></tr></table><script>ignored()</script></body></html>",
    );
    assert_eq!(reported(&input, InputFormat::Html), EXPECTED);
    let (_md_dir, markdown, _) = converted(&input, OutputFormat::Markdown);
    assert_eq!(in_markdown(&markdown), EXPECTED);
    let (_docx_dir, docx, _) = converted(&input, OutputFormat::Docx);
    assert_eq!(reported(&docx, InputFormat::Docx), EXPECTED);
}

fn check_packaged(from: OutputFormat, format: InputFormat, targets: &[OutputFormat]) {
    let (_dir, markdown) = file("a.md", MARKDOWN.as_bytes());
    let (_package_dir, package, _) = converted(&markdown, from);
    let source = reported(&package, format);
    for &to in targets {
        let (_out, output, _) = converted(&package, to);
        let written = match to {
            OutputFormat::Html => in_html(&output),
            OutputFormat::Markdown => in_markdown(&output),
            _ => reported(&output, InputFormat::Docx),
        };
        assert_eq!(written, source, "{to:?}");
    }
}

#[test]
fn docx_outline_matches_what_it_converts_to() {
    check_packaged(
        OutputFormat::Docx,
        InputFormat::Docx,
        &[OutputFormat::Html, OutputFormat::Markdown],
    );
}

#[test]
fn odt_outline_matches_what_it_converts_to() {
    check_packaged(
        OutputFormat::Odt,
        InputFormat::Odt,
        &[OutputFormat::Docx, OutputFormat::Markdown],
    );
}

#[test]
fn epub_outline_matches_what_it_converts_to() {
    check_packaged(
        OutputFormat::Epub,
        InputFormat::Epub,
        &[
            OutputFormat::Html,
            OutputFormat::Docx,
            OutputFormat::Markdown,
        ],
    );
}

#[test]
fn eml_outline_matches_its_html() {
    let (_dir, input) = file(
        "a.eml",
        b"From: a@example.com\r\nTo: b@example.com\r\nSubject: parity\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<h2>Part</h2><p><a href=\"https://example.com/a\">a</a></p><table><tr><th>x</th></tr><tr><td>1</td></tr></table>\r\n",
    );
    let source = reported(&input, InputFormat::Eml);
    let (_out, html, _) = converted(&input, OutputFormat::Html);
    assert_eq!(in_html(&html), source);
}

fn pdf(pages: usize) -> Vec<u8> {
    let kids: String = (0..pages)
        .map(|page| format!("{} 0 R ", 4 + 2 * page))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_owned(),
    ];
    for page in 0..pages {
        let content = format!("BT /F1 12 Tf 72 720 Td (Page number {page}) Tj ET");
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * page
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend(format!("{} 0 obj\n{object}\nendobj\n", index + 1).bytes());
    }
    let table = bytes.len();
    bytes.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        bytes.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    bytes.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    bytes
}

#[test]
fn pdf_page_count_matches_the_converted_report_and_text() {
    let (_dir, input) = file("a.pdf", &pdf(3));
    let info = described(&input, InputFormat::Pdf).pdf.expect("PDF");
    assert_eq!(info.pages, 3);
    for to in [
        OutputFormat::Docx,
        OutputFormat::Html,
        OutputFormat::Markdown,
    ] {
        let (_out, _, report) = converted(&input, to);
        assert_eq!(
            report.document.expect("report").pages,
            Some(info.pages),
            "{to:?}"
        );
    }
    let (_out, text, _) = converted(&input, OutputFormat::PlainText);
    let text = std::fs::read_to_string(text).expect("read text");
    assert_eq!(text.matches("Page number").count(), info.pages);
}

fn package(name: &str, parts: &[(&str, String)]) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).expect("create"));
    for (part, body) in parts {
        zip.start_file(*part, SimpleFileOptions::default())
            .expect("part");
        zip.write_all(body.as_bytes()).expect("body");
    }
    zip.finish().expect("finish");
    (dir, path)
}

const PPTX_SPACES: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";

fn relationships(entries: &[(String, &str, String)]) -> String {
    let body: String = entries
        .iter()
        .map(|(id, kind, target)| {
            format!("<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{target}\"/>")
        })
        .collect();
    format!("<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{body}</Relationships>")
}

fn pptx(slides: usize) -> (TempDir, PathBuf) {
    let ids: String = (1..=slides)
        .map(|n| format!("<p:sldId id=\"{}\" r:id=\"rId{n}\"/>", 255 + n))
        .collect();
    let overrides: String = (1..=slides)
        .map(|n| format!("<Override PartName=\"/ppt/slides/slide{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"))
        .collect();
    let mut parts = vec![
        (
            "[Content_Types].xml".to_owned(),
            format!("<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>{overrides}</Types>"),
        ),
        (
            "_rels/.rels".to_owned(),
            relationships(&[("rId1".to_owned(), "officeDocument", "ppt/presentation.xml".to_owned())]),
        ),
        (
            "ppt/presentation.xml".to_owned(),
            format!("<?xml version=\"1.0\"?><p:presentation {PPTX_SPACES}><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"9144000\" cy=\"6858000\"/></p:presentation>"),
        ),
        (
            "ppt/_rels/presentation.xml.rels".to_owned(),
            relationships(
                &(1..=slides)
                    .map(|n| (format!("rId{n}"), "slide", format!("slides/slide{n}.xml")))
                    .collect::<Vec<_>>(),
            ),
        ),
    ];
    for n in 1..=slides {
        parts.push((
            format!("ppt/slides/slide{n}.xml"),
            format!("<?xml version=\"1.0\"?><p:sld {PPTX_SPACES}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Box\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"3000000\" cy=\"1000000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:t>Slide {n}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"),
        ));
    }
    let borrowed: Vec<(&str, String)> = parts
        .iter()
        .map(|(name, body)| (name.as_str(), body.clone()))
        .collect();
    package("a.pptx", &borrowed)
}

fn odp(slides: usize) -> (TempDir, PathBuf) {
    let pages: String = (1..=slides)
        .map(|n| format!("<draw:page draw:name=\"page{n}\" draw:master-page-name=\"m\"><draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"2cm\"><draw:text-box><text:p>Slide {n}</text:p></draw:text-box></draw:frame></draw:page>"))
        .collect();
    let spaces = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" office:version=\"1.2\"";
    package(
        "a.odp",
        &[
            ("mimetype", "application/vnd.oasis.opendocument.presentation".to_owned()),
            (
                "content.xml",
                format!("<?xml version=\"1.0\"?><office:document-content {spaces}><office:body><office:presentation>{pages}</office:presentation></office:body></office:document-content>"),
            ),
            (
                "styles.xml",
                format!("<?xml version=\"1.0\"?><office:document-styles {spaces}><office:automatic-styles><style:page-layout style:name=\"l\"><style:page-layout-properties fo:page-width=\"25cm\" fo:page-height=\"19cm\"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"m\" style:page-layout-name=\"l\"/></office:master-styles></office:document-styles>"),
            ),
            (
                "META-INF/manifest.xml",
                "<?xml version=\"1.0\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.presentation\"/></manifest:manifest>".to_owned(),
            ),
        ],
    )
}

fn check_deck(input: &Path, format: InputFormat, slides: usize) {
    let presentation = described(input, format).presentation.expect("deck");
    assert_eq!(presentation.slides, slides);
    let (_out, output, report) = converted(input, OutputFormat::Pdf);
    assert_eq!(report.document.expect("report").pages, Some(slides));
    let bytes = std::fs::read(output).expect("read PDF");
    let text = String::from_utf8_lossy(&bytes);
    let pages = text.matches("/Type /Page").count() - text.matches("/Type /Pages").count();
    assert_eq!(pages, slides, "page objects");
}

#[test]
fn pptx_slides_become_one_page_each() {
    let (_dir, input) = pptx(3);
    check_deck(&input, InputFormat::Pptx, 3);
}

#[test]
fn odp_slides_become_one_page_each() {
    let (_dir, input) = odp(4);
    check_deck(&input, InputFormat::Odp, 4);
}
