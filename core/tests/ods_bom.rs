use crate::common::error_fields::field;
use crate::common::ods_book::{document, jsonl, package, stored};
use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};

const BOM: &[u8] = b"\xEF\xBB\xBF";
const NAMESPACES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0""#;
const EXPECTED: &str = "{\"a\":\"1\",\"b\":\"2\"}\n";

fn content(indent: &str) -> String {
    let cell = |value: &str| {
        format!(
            "<table:table-cell office:value-type=\"string\">{indent}<text:p>{value}</text:p>{indent}</table:table-cell>"
        )
    };
    let row = |first: &str, second: &str| {
        format!(
            "<table:table-row>{indent}{}{indent}{}{indent}</table:table-row>",
            cell(first),
            cell(second)
        )
    };
    document(&format!(
        "<table:table table:name=\"S\">{}{}</table:table>",
        row("a", "b"),
        row("1", "2")
    ))
}

fn utf16(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

fn with_bom(text: &str) -> Vec<u8> {
    [BOM, text.as_bytes()].concat()
}

fn converts(content: Vec<u8>) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    jsonl(&stored(dir.path(), "book.ods", content))
}

#[test]
fn a_content_part_converts_alike_with_and_without_a_byte_order_mark() {
    for indent in ["", "\n", "\n  "] {
        let content = content(indent);
        for bytes in [
            content.clone().into_bytes(),
            with_bom(&content),
            utf16(&content),
        ] {
            assert_eq!(converts(bytes).unwrap(), EXPECTED, "{indent:?}");
        }
    }
}

#[test]
fn stray_text_after_a_utf8_bom_is_still_refused() {
    let stray = content("\n").replace(
        "</table:table-cell>\n<table:table-cell",
        "</table:table-cell>stray<table:table-cell",
    );
    assert!(converts(with_bom(&stray)).is_err());
}

#[test]
fn a_utf8_bom_inside_the_content_part_is_left_alone() {
    let indented = content("\n").replacen("<?xml version=\"1.0\" encoding=\"UTF-8\"?>", "", 1);
    let (head, tail) = indented.split_at(indented.find("<office:body>").unwrap());
    let inside = [head.as_bytes(), BOM, tail.as_bytes()].concat();
    assert_eq!(converts(inside).unwrap(), EXPECTED);
}

#[test]
fn a_content_part_with_two_utf8_boms_is_refused_as_a_damaged_workbook() {
    let dir = tempfile::tempdir().unwrap();
    let book = stored(
        dir.path(),
        "book.ods",
        [BOM, &with_bom(&content("\n"))].concat(),
    );
    let options = options_for(OutputFormat::Jsonl);
    let error = convert(&book, &dir.path().join("book.jsonl"), &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "invalid-data");
    assert_eq!(
        field(&error, "detailTag").as_deref(),
        Some("workbook-damaged"),
        "{error}"
    );
    assert_eq!(
        field(&error, "detail").as_deref(),
        Some("its content.xml starts with two UTF-8 byte-order marks"),
        "{error}"
    );
}

#[test]
fn a_utf8_bom_in_the_other_parts_is_ignored() {
    for part in ["styles.xml", "meta.xml", "settings.xml"] {
        let dir = tempfile::tempdir().unwrap();
        let book = package(
            dir.path(),
            "book.ods",
            zip::CompressionMethod::Stored,
            &[
                ("content.xml", content("\n").as_bytes()),
                (
                    part,
                    &with_bom(&format!(
                        "<?xml version=\"1.0\"?><office:document-{} {NAMESPACES}/>",
                        part.trim_end_matches(".xml")
                    )),
                ),
            ],
        );
        assert_eq!(jsonl(&book).unwrap(), EXPECTED, "{part}");
    }
}
