use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use iqleb_core::{convert_to_writer, ConvertOptions, OutputFormat};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub(super) const WORD_NAMESPACE: &str =
    "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub(super) const RELATIONSHIP_BASE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CONTENT_TYPES: &str = "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
const APPLE_DOUBLE: &[u8] = b"\x00\x05\x16\x07\x00\x02\x00\x00Mac OS X\0\0\0\0\0\0\0\0";
const NOT_XML: &[u8] = b"\x00\x01notxml";

fn relationships(entries: &[(&str, &str)]) -> String {
    let entries: String = entries
        .iter()
        .enumerate()
        .map(|(index, (kind, target))| {
            format!(
                "<Relationship Id=\"rId{}\" Type=\"{RELATIONSHIP_BASE}/{kind}\" Target=\"{target}\"/>",
                index + 1
            )
        })
        .collect();
    format!(
        "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{entries}</Relationships>"
    )
}

fn document() -> String {
    format!(
        "<?xml version=\"1.0\"?><w:document xmlns:w=\"{WORD_NAMESPACE}\"><w:body><w:p><w:r><w:t>Hello from a Mac</w:t></w:r></w:p></w:body></w:document>"
    )
}

fn docx(document_relationships: &[(&str, &str)], parts: &[(&str, &[u8])]) -> (TempDir, PathBuf) {
    docx_with_main(document().as_bytes(), document_relationships, parts)
}

pub(super) fn docx_with_main(
    main: &[u8],
    document_relationships: &[(&str, &str)],
    parts: &[(&str, &[u8])],
) -> (TempDir, PathBuf) {
    docx_with_root(
        main,
        &[("officeDocument", "word/document.xml")],
        document_relationships,
        parts,
    )
}

fn docx_with_root(
    main: &[u8],
    root_relationships: &[(&str, &str)],
    document_relationships: &[(&str, &str)],
    parts: &[(&str, &[u8])],
) -> (TempDir, PathBuf) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let path = temp.path().join("input.docx");
    let mut zip = ZipWriter::new(File::create(&path).expect("create DOCX"));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let root = relationships(root_relationships);
    let document_rels = relationships(document_relationships);
    let mut all: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/_rels/document.xml.rels", document_rels.as_bytes()),
        ("word/document.xml", main),
    ];
    all.extend_from_slice(parts);
    for (name, bytes) in all {
        zip.start_file(name, options).expect("start part");
        zip.write_all(bytes).expect("write part");
    }
    zip.finish().expect("finish DOCX");
    (temp, path)
}

pub(super) fn convert(path: &std::path::Path, to: OutputFormat) -> Result<String, String> {
    let mut bytes = Vec::new();
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert_to_writer(path, &options, &mut bytes, |_| {}).map_err(|error| error.to_string())?;
    Ok(String::from_utf8(bytes).expect("UTF-8 output"))
}

fn assert_converts(parts: &[(&str, &[u8])]) {
    let (_temp, path) = docx(&[], parts);
    for to in [OutputFormat::Markdown, OutputFormat::PlainText] {
        assert_eq!(
            convert(&path, to).expect("converts").trim(),
            "Hello from a Mac"
        );
    }
}

fn assert_refused(
    document_relationships: &[(&str, &str)],
    parts: &[(&str, &[u8])],
    expected: &str,
) {
    let (_temp, path) = docx(document_relationships, parts);
    let message = convert(&path, OutputFormat::Markdown).expect_err(&format!(
        "{:?} converted",
        parts.iter().map(|p| p.0).collect::<Vec<_>>()
    ));
    assert!(message.contains(expected), "{message}");
}

#[test]
fn a_macos_resource_fork_entry_does_not_block_conversion() {
    assert_converts(&[("__MACOSX/._document.xml", APPLE_DOUBLE)]);
    assert_converts(&[("__MACOSX/word/._document.xml", APPLE_DOUBLE)]);
    assert_converts(&[("__MACOSX/word/_rels/._document.xml.rels", APPLE_DOUBLE)]);
    assert_converts(&[("__MACOSX/._[Content_Types].xml", APPLE_DOUBLE)]);
    assert_converts(&[("__MACOSX/_rels/._.rels", APPLE_DOUBLE)]);
}

#[test]
fn a_resource_fork_look_alike_of_a_package_manifest_is_still_refused() {
    for name in [
        "__MACOSX/[Content_Types].xml",
        "__MACOSX/_rels/.rels",
        "__MACOSX/word/_rels/document.xml.rels",
        "__macosx/word/_rels/._document.xml.rels",
        "xx/__MACOSX/word/_rels/._document.xml.rels",
        "__MACOSX._document.xml.rels",
    ] {
        assert_refused(&[], &[(name, NOT_XML)], "no balanced root element");
    }
}

#[test]
fn unreferenced_look_alikes_of_the_resource_fork_folder_are_waived_only_as_unreferenced() {
    for name in ["__macosx/._d.xml", "xx/__MACOSX/._d.xml", "__MACOSX._d.xml"] {
        assert_converts(&[(name, APPLE_DOUBLE)]);
        assert_refused(
            &[("customXml", &format!("../{name}"))],
            &[(name, APPLE_DOUBLE)],
            "no balanced root element",
        );
    }
}

#[test]
fn a_referenced_resource_fork_entry_is_refused_for_every_relationship_type() {
    for kind in [
        "header",
        "footer",
        "footnotes",
        "endnotes",
        "styles",
        "numbering",
        "comments",
        "settings",
        "theme",
        "fontTable",
        "glossaryDocument",
        "customXml",
    ] {
        assert_refused(
            &[(kind, "../__MACOSX/._d.xml")],
            &[("__MACOSX/._d.xml", APPLE_DOUBLE)],
            "__MACOSX/._d.xml: XML document has no balanced root element",
        );
    }
}

#[test]
fn a_resource_fork_entry_on_a_relationship_chain_is_refused_with_the_rootless_part() {
    let chain = relationships(&[("customXml", "../customXml/item2.xml")]);
    assert_refused(
        &[("customXml", "../__MACOSX/._a.xml")],
        &[
            ("__MACOSX/._a.xml", b"<a/>"),
            ("__MACOSX/_rels/._a.xml.rels", chain.as_bytes()),
            ("customXml/item2.xml", NOT_XML),
        ],
        "customXml/item2.xml: XML document has no balanced root element",
    );
}

#[test]
fn a_root_relationship_to_a_rootless_resource_fork_is_refused_as_a_reached_part() {
    let (_temp, path) = docx_with_root(
        document().as_bytes(),
        &[("officeDocument", "__MACOSX/._d.xml")],
        &[],
        &[("__MACOSX/._d.xml", APPLE_DOUBLE)],
    );
    let message = convert(&path, OutputFormat::Markdown).expect_err("refused");
    assert!(
        message.contains("__MACOSX/._d.xml: XML document has no balanced root element"),
        "{message}"
    );
}

#[test]
fn an_entry_referenced_from_the_root_relationships_is_refused() {
    let (_temp, path) = docx_with_root(
        document().as_bytes(),
        &[
            ("officeDocument", "word/document.xml"),
            ("customXml", "customXml/item1.xml"),
        ],
        &[],
        &[("customXml/item1.xml", NOT_XML)],
    );
    let message = convert(&path, OutputFormat::Markdown).expect_err("refused");
    assert!(
        message.contains("customXml/item1.xml: XML document has no balanced root element"),
        "{message}"
    );
}

#[test]
fn a_referenced_truncated_entry_is_refused() {
    assert_refused(
        &[("customXml", "../customXml/item1.xml")],
        &[("customXml/item1.xml", b"<a>")],
        "customXml/item1.xml: XML document has no balanced root element",
    );
    assert_converts(&[("customXml/item1.xml", b"<a>")]);
}

#[test]
fn an_unreferenced_entry_that_is_not_xml_does_not_block_conversion() {
    assert_converts(&[("customXml/item1.xml", NOT_XML)]);
    assert_converts(&[("word/stray.xml", b"")]);
}

#[test]
fn an_unreferenced_well_formed_entry_with_a_doctype_is_still_refused() {
    let doctype: &[u8] = b"<!DOCTYPE a [<!ENTITY x \"y\">]><a>&x;</a>";
    assert_refused(&[], &[("customXml/item1.xml", doctype)], "DOCTYPE");
    assert_refused(&[], &[("__MACOSX/._x.xml", doctype)], "DOCTYPE");
}

#[test]
fn a_referenced_entry_that_is_not_xml_is_still_refused() {
    assert_refused(
        &[("customXml", "../customXml/item1.xml")],
        &[("customXml/item1.xml", NOT_XML)],
        "no balanced root element",
    );
    assert_refused(
        &[("styles", "styles.xml")],
        &[("word/styles.xml", NOT_XML)],
        "no balanced root element",
    );
}

#[test]
fn an_entry_reached_through_a_chain_of_relationships_is_still_refused() {
    let chain = relationships(&[("image", "../customXml/item2.xml")]);
    assert_refused(
        &[("customXml", "../customXml/item1.xml")],
        &[
            ("customXml/item1.xml", b"<a/>"),
            ("customXml/_rels/item1.xml.rels", chain.as_bytes()),
            ("customXml/item2.xml", NOT_XML),
        ],
        "customXml/item2.xml: XML document has no balanced root element",
    );
}

#[test]
fn the_main_parts_and_the_package_manifests_are_never_exempt() {
    for name in [
        "word/styles.xml",
        "word/numbering.xml",
        "docProps/core.xml",
        "word/_rels/stray.xml.rels",
    ] {
        assert_refused(&[], &[(name, NOT_XML)], "no balanced root element");
    }
}

#[test]
fn an_unbalanced_unreferenced_entry_with_a_relationship_cycle_or_missing_target_keeps_the_cycle_refusal(
) {
    let cycle = relationships(&[("customXml", "item1.xml")]);
    assert_refused(
        &[("customXml", "../customXml/item1.xml")],
        &[
            ("customXml/item1.xml", b"<a/>"),
            ("customXml/_rels/item1.xml.rels", cycle.as_bytes()),
        ],
        "cycle",
    );
    assert_refused(
        &[("customXml", "../customXml/absent.xml")],
        &[],
        "absent from the package",
    );
}

#[test]
fn a_malformed_main_part_is_named_before_a_later_defect() {
    let (_temp, path) = docx_with_main(
        NOT_XML,
        &[],
        &[(
            "customXml/_rels/item1.xml.rels",
            relationships(&[("customXml", "absent.xml")]).as_bytes(),
        )],
    );
    let message = convert(&path, OutputFormat::Markdown).expect_err("refused");
    assert!(
        message.contains("word/document.xml: XML document has no balanced root element"),
        "{message}"
    );
}

const REAL_APPLE_DOUBLE: &[u8] =
    b"\x00\x05\x16\x07\x00\x02\x00\x00Mac OS X        \x00\x00\x80\x81\xff\xfe";
const PNG_HEADER: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
const NOT_UTF8: &str = "the XML is not valid UTF-8";

fn converted(parts: &[(&str, &[u8])]) -> Vec<String> {
    let (_temp, path) = docx(&[], parts);
    [OutputFormat::Markdown, OutputFormat::PlainText]
        .into_iter()
        .map(|to| convert(&path, to).expect("converts"))
        .collect()
}

#[test]
fn an_unreferenced_entry_that_is_not_utf_8_converts_like_the_package_without_it() {
    let baseline = converted(&[]);
    for (name, bytes) in [
        ("__MACOSX/._document.xml", REAL_APPLE_DOUBLE),
        ("customXml/item1.xml", PNG_HEADER),
        ("word/stray.xml", b"\x80"),
        ("word/stray.xml", b"<a>text \x80 more</a>"),
        ("word/stray.xml", b"\xff\xfe\xfd"),
        ("word/stray.xml", b"\xfe\xff\x00"),
        ("word/stray.xml", b"\xff\xfe\x00\xd8a\x00"),
        ("word/stray.xml", b"<\x00a\x00>\x00"),
        ("__MACOSX/._document.xml", b"\xff\xfe\x00\x05\x16\x07\x00"),
    ] {
        assert_eq!(converted(&[(name, bytes)]), baseline, "{name}");
    }
}

#[test]
fn an_unreferenced_entry_that_is_not_utf_8_is_read_to_its_end() {
    let mut long = b"\x80<a>".to_vec();
    long.extend(vec![b' '; 300 * 1024]);
    long.push(0x81);
    assert_eq!(converted(&[("customXml/item1.xml", &long)]), converted(&[]));
}

#[test]
fn the_scan_of_an_unreferenced_entry_stops_at_its_first_bytes_that_are_not_utf_8() {
    let entry: &[u8] = b"\x80<!DOCTYPE a [<!ENTITY x \"y\">]><a>&x;</a>";
    assert_eq!(converted(&[("customXml/item1.xml", entry)]), converted(&[]));
    assert_refused(
        &[("customXml", "../customXml/item1.xml")],
        &[("customXml/item1.xml", entry)],
        &format!("customXml/item1.xml: {NOT_UTF8}"),
    );
}

#[test]
fn a_referenced_entry_that_is_not_utf_8_is_refused_with_the_decoding_sentence() {
    for (kind, target, name, bytes) in [
        (
            "customXml",
            "../customXml/item1.xml",
            "customXml/item1.xml",
            PNG_HEADER,
        ),
        (
            "customXml",
            "../__MACOSX/._d.xml",
            "__MACOSX/._d.xml",
            REAL_APPLE_DOUBLE,
        ),
        ("styles", "styles.xml", "word/styles.xml", b"\x80"),
    ] {
        assert_refused(
            &[(kind, target)],
            &[(name, bytes)],
            &format!("{name}: {NOT_UTF8}"),
        );
    }
}

#[test]
fn an_entry_on_a_relationship_chain_that_is_not_utf_8_is_refused() {
    let chain = relationships(&[("customXml", "../customXml/item2.xml")]);
    assert_refused(
        &[("customXml", "../customXml/item1.xml")],
        &[
            ("customXml/item1.xml", b"<a/>"),
            ("customXml/_rels/item1.xml.rels", chain.as_bytes()),
            ("customXml/item2.xml", PNG_HEADER),
        ],
        &format!("customXml/item2.xml: {NOT_UTF8}"),
    );
}

#[test]
fn the_main_parts_that_are_not_utf_8_are_never_exempt() {
    for name in [
        "word/styles.xml",
        "word/numbering.xml",
        "docProps/core.xml",
        "word/_rels/stray.xml.rels",
        "__MACOSX/[Content_Types].xml",
    ] {
        assert_refused(&[], &[(name, b"\x80\x81")], NOT_UTF8);
    }
}

#[test]
fn an_unreferenced_entry_keeps_its_other_refusals_before_the_bytes_that_are_not_utf_8() {
    assert_refused(
        &[],
        &[(
            "customXml/item1.xml",
            b"<!DOCTYPE a [<!ENTITY x \"y\">]><a>&x;\x80",
        )],
        "DOCTYPE",
    );
    assert_refused(
        &[],
        &[("word/stray.xml", b"<a><?pi x?>\x80")],
        "processing instructions",
    );
}

#[test]
fn an_unreferenced_entry_that_is_not_utf_16_after_a_byte_order_mark_is_read_to_its_end() {
    let mut long = b"\xff\xfe\x00\xd8".to_vec();
    for _ in 0..150 * 1024 {
        long.extend_from_slice(b"a\x00");
    }
    long.push(0x01);
    assert_eq!(converted(&[("customXml/item1.xml", &long)]), converted(&[]));
}

#[test]
fn a_referenced_entry_that_is_not_utf_16_keeps_the_utf_16_sentence() {
    for (bytes, sentence) in [
        (
            &b"\xff\xfe\xfd"[..],
            "UTF-16 part has an odd number of bytes",
        ),
        (
            &b"\xff\xfe\x00\xd8a\x00"[..],
            "UTF-16 part has an unpaired surrogate",
        ),
        (
            &b"<\x00a\x00>\x00"[..],
            "UTF-16 XML without a byte-order mark is not supported",
        ),
    ] {
        assert_refused(
            &[("customXml", "../customXml/item1.xml")],
            &[("customXml/item1.xml", bytes)],
            sentence,
        );
        assert_refused(&[], &[("word/styles.xml", bytes)], sentence);
    }
}

#[test]
fn an_unreferenced_entry_with_another_syntax_error_is_still_refused() {
    for entry in [&b"<a></b>"[..], &b"<a b></a>"[..], &b"<a><b></a>"[..]] {
        assert_refused(&[], &[("word/stray.xml", entry)], "word/stray.xml:");
    }
}
