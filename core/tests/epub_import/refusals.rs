use super::support::*;

fn with_opf(mut entries: Vec<Entry>, opf_text: String) -> Vec<Entry> {
    entries[1] = entry("OEBPS/content.opf", opf_text);
    entries
}

fn simple_opf(metadata: &str, spine: &str) -> String {
    let (manifest, _) = chapter_manifest(1);
    opf("3.0", metadata, &manifest, spine)
}

#[test]
fn adobe_style_encryption_is_refused_as_drm_and_never_circumvented() {
    let mut entries = book(&["<p>secret</p>"]);
    entries.push(entry(
        "META-INF/encryption.xml",
        r#"<?xml version="1.0"?><encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes128-cbc"/><enc:CipherData><enc:CipherReference URI="OEBPS/ch1.xhtml"/></enc:CipherData></enc:EncryptedData></encryption>"#,
    ));
    let (code, message) = refusal(&entries);
    assert_eq!(code, "encrypted");
    assert!(message.starts_with("epub-drm:"), "{message}");
    assert!(message.contains("DRM"), "{message}");
    assert!(message.contains("does not remove"), "{message}");
}

#[test]
fn rights_and_fairplay_markers_are_refused_as_drm() {
    for marker in ["META-INF/rights.xml", "META-INF/sinf.xml"] {
        let mut entries = book(&["<p>x</p>"]);
        entries.push(entry(marker, "<rights/>"));
        let (code, message) = refusal(&entries);
        assert_eq!(
            (code, message.starts_with("epub-drm:")),
            ("encrypted", true)
        );
    }
}

#[test]
fn font_obfuscation_alone_is_ignored() {
    let mut entries = book(&["<p>readable</p>"]);
    entries.push(entry(
        "META-INF/encryption.xml",
        r#"<?xml version="1.0"?><encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="http://www.idpf.org/2008/embedding"/><enc:CipherData><enc:CipherReference URI="OEBPS/font.otf"/></enc:CipherData></enc:EncryptedData><enc:EncryptedData><enc:EncryptionMethod Algorithm="http://ns.adobe.com/pdf/enc#RC"/><enc:CipherData><enc:CipherReference URI="OEBPS/font2.otf"/></enc:CipherData></enc:EncryptedData></encryption>"#,
    ));
    entries.push(entry("OEBPS/font.otf", "scrambled"));
    entries.push(entry("OEBPS/font2.otf", "scrambled"));
    let document = read_entries(&entries).expect("obfuscated fonts do not block reading");
    assert_eq!(paragraph_texts(&document), ["readable"]);
}

#[test]
fn an_obfuscated_content_document_is_refused_as_encrypted() {
    let mut entries = book(&["<p>x</p>"]);
    entries.push(entry(
        "META-INF/encryption.xml",
        r#"<?xml version="1.0"?><encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="http://www.idpf.org/2008/embedding"/><enc:CipherData><enc:CipherReference URI="OEBPS/ch1.xhtml"/></enc:CipherData></enc:EncryptedData></encryption>"#,
    ));
    let (code, message) = refusal(&entries);
    assert_eq!(code, "encrypted");
    assert!(message.contains("content document"), "{message}");
}

#[test]
fn fixed_layout_declarations_are_refused_with_their_own_message() {
    let cases = [
        simple_opf(
            "<dc:title>F</dc:title><meta property=\"rendition:layout\">pre-paginated</meta>",
            "<spine><itemref idref=\"c1\"/></spine>",
        ),
        simple_opf(
            "<dc:title>F</dc:title><meta name=\"fixed-layout\" content=\"true\"/>",
            "<spine><itemref idref=\"c1\"/></spine>",
        ),
        simple_opf(
            "<dc:title>F</dc:title>",
            "<spine><itemref idref=\"c1\" properties=\"rendition:layout-pre-paginated\"/></spine>",
        ),
    ];
    for opf_text in cases {
        let entries = with_opf(book(&["<p>x</p>"]), opf_text);
        let (code, message) = refusal(&entries);
        assert_eq!(code, "unsupported-feature");
        assert!(message.starts_with("epub-fixed-layout:"), "{message}");
        assert!(message.contains("fixed-layout"), "{message}");
    }
    let mut entries = book(&["<p>x</p>"]);
    entries.push(entry(
        "META-INF/com.apple.ibooks.display-options.xml",
        "<display_options><platform name=\"*\"><option name=\"fixed-layout\">true</option></platform></display_options>",
    ));
    assert_eq!(refusal(&entries).0, "unsupported-feature");
}

#[test]
fn malformed_packages_refuse_with_specific_messages() {
    let cases: Vec<(Vec<Entry>, &str, &str)> = vec![
        (
            vec![entry("OEBPS/content.opf", "<package/>")],
            "malformed",
            "epub-container:",
        ),
        (
            {
                let mut entries = book(&["<p>x</p>"]);
                entries[0] = entry("META-INF/container.xml", "<container/>");
                entries
            },
            "malformed",
            "container.xml names no OPF",
        ),
        (
            {
                let mut entries = book(&["<p>x</p>"]);
                entries[0] = entry(
                    "META-INF/container.xml",
                    CONTAINER.replace("OEBPS/content.opf", "OEBPS/missing.opf"),
                );
                entries
            },
            "malformed",
            "not in the archive",
        ),
        (
            with_opf(
                book(&["<p>x</p>"]),
                simple_opf("<dc:title>x</dc:title>", "<spine><itemref idref=\"nope\"/></spine>"),
            ),
            "malformed",
            "manifest does not list",
        ),
        (
            with_opf(book(&["<p>x</p>"]), simple_opf("<dc:title>x</dc:title>", "<spine/>")),
            "malformed",
            "empty spine",
        ),
        (
            with_opf(
                book(&["<p>x</p>"]),
                simple_opf("<dc:title>x</dc:title>", "<spine><itemref idref=\"c1\"/><itemref idref=\"c9\"/></spine>")
                    .replace("</manifest>", "<item id=\"c9\" href=\"gone.xhtml\" media-type=\"application/xhtml+xml\"/></manifest>"),
            ),
            "malformed",
            "not in the package",
        ),
        (
            {
                let mut entries = book(&["<p>x</p>"]);
                entries[2] = entry("OEBPS/ch1.xhtml", "<html><body><p>unclosed</body></html>");
                entries
            },
            "malformed",
            "ch1.xhtml",
        ),
        (
            with_opf(
                book(&["<p>x</p>"]),
                simple_opf("<dc:title>x</dc:title>", "<spine><itemref idref=\"c1\"/></spine>")
                    .replace("version=\"3.0\"", "version=\"1.0\""),
            ),
            "unsupported-feature",
            "not supported",
        ),
        (
            book(&["<div> </div>"]),
            "unsupported-content",
            "no readable text",
        ),
        (
            with_opf(
                book(&["<p>x</p>"]),
                simple_opf("<dc:title>x</dc:title>", "<spine><itemref idref=\"r\"/></spine>")
                    .replace("</manifest>", "<item id=\"r\" href=\"https://example.org/c.xhtml\" media-type=\"application/xhtml+xml\"/></manifest>"),
            ),
            "external-resource",
            "outside the package",
        ),
    ];
    for (entries, code, fragment) in cases {
        let (actual_code, message) = refusal(&entries);
        assert_eq!(actual_code, code, "{message}");
        assert!(message.contains(fragment), "{fragment} in {message}");
    }
}

#[test]
fn a_wrong_mimetype_or_a_non_zip_file_is_not_an_epub() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("book.epub");
    std::fs::write(&path, b"not a zip archive at all").expect("write");
    match iqleb_core::rich_content::read_epub(&path).expect_err("refused") {
        iqleb_core::rich_content::EpubReadError::Refused { code, .. } => {
            assert_eq!(code, "malformed")
        }
        other => panic!("{other}"),
    }

    use std::io::Write;
    let path = dir.path().join("other.epub");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).expect("create"));
    writer
        .start_file(
            "mimetype",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .expect("start");
    writer.write_all(b"application/zip").expect("write");
    writer
        .start_file(
            "META-INF/container.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .expect("start");
    writer.write_all(CONTAINER.as_bytes()).expect("write");
    writer.finish().expect("finish");
    match iqleb_core::rich_content::read_epub(&path).expect_err("refused") {
        iqleb_core::rich_content::EpubReadError::Refused { message, .. } => {
            assert!(message.contains("mimetype"), "{message}")
        }
        other => panic!("{other}"),
    }
}
