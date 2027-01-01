use crate::common::reason_locales::assert_reasons;
use crate::common::rich::PNG;

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;

use iqleb_core::rich_content::{diagnostic_reason_ids, read_epub};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

const UNREACHABLE: &str = "epub-image-too-large-omitted";

fn chapter(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>t</title><link rel=\"stylesheet\" href=\"s.css\"/></head><body>{body}</body></html>"
    )
}

fn write_book(entries: &[(&str, Vec<u8>)]) -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("book.epub");
    let mut writer = ZipWriter::new(File::create(&path).expect("create epub"));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer.start_file("mimetype", stored).expect("mimetype");
    writer.write_all(b"application/epub+zip").expect("mimetype");
    for (name, bytes) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .expect("entry");
        writer.write_all(bytes).expect("entry bytes");
    }
    writer.finish().expect("finish epub");
    (dir, path)
}

fn opf(manifest: &str, spine: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"id\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>T</dc:title></metadata><manifest>{manifest}</manifest><spine>{spine}</spine></package>"
    )
}

#[test]
fn every_epub_reason_has_matching_locale_text() {
    let body = concat!(
        "<script>x</script><svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mi>x</mi></math>",
        "<audio src=\"a.mp3\"/><iframe src=\"https://example.org\"></iframe>",
        "<p><s>x</s></p>",
        "<form><p>Name</p></form><blockquote><p>q</p></blockquote>",
        "<img src=\"https://example.org/r.png\"/><img src=\"b.gif\"/><img src=\"missing.png\"/>",
        "<p><a href=\"javascript:x\">bad</a></p>",
        "<table><tr><td>outer<table><tr><td>inner</td></tr></table></td><td colspan=\"2\">w</td></tr>",
        "<tr><td><img src=\"a.png\"/></td></tr></table>",
        "<img src=\"a.png\"/>"
    );
    let entries = [
        ("META-INF/container.xml", CONTAINER.as_bytes().to_vec()),
        (
            "OEBPS/content.opf",
            opf(
                "<item id=\"c1\" href=\"ch1.xhtml\" media-type=\"application/xhtml+xml\"/><item id=\"f\" href=\"f.otf\" media-type=\"font/otf\"/><item id=\"r\" href=\"https://example.org/r.css\" media-type=\"text/css\"/>",
                "<itemref idref=\"c1\"/><itemref idref=\"f\"/>",
            )
            .into_bytes(),
        ),
        ("OEBPS/ch1.xhtml", chapter(body).into_bytes()),
        ("OEBPS/s.css", b"p{}".to_vec()),
        ("OEBPS/f.otf", b"font".to_vec()),
        ("OEBPS/a.png", PNG.to_vec()),
        ("OEBPS/b.gif", b"GIF89a".to_vec()),
    ];
    let (_dir, path) = write_book(&entries);
    let report = read_epub(&path).expect("EPUB reads");
    let mut seen = BTreeSet::new();
    assert_reasons(&report.document.diagnostics, &mut seen);
    let missing: Vec<_> = diagnostic_reason_ids()
        .into_iter()
        .filter(|id| {
            id.starts_with("epub-") && !id.starts_with("epub-write-") && *id != UNREACHABLE
        })
        .filter(|id| !seen.contains(*id))
        .collect();
    assert!(missing.is_empty(), "uncovered ids: {missing:?}");
}
