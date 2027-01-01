use iqleb_core::OutputFormat;

use super::support::{convert_record, refusal};

fn refusal_of(text: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.xml");
    std::fs::write(&input, text).unwrap();
    convert_record(&input, OutputFormat::Csv, None)
        .unwrap_err()
        .to_string()
}

#[test]
fn entity_expansion_is_refused_before_anything_expands() {
    let message = refusal("entity_expansion.xml", None);
    assert!(message.contains("DOCTYPE"), "{message}");
    assert!(message.contains("no entity is expanded"), "{message}");
}

#[test]
fn an_external_entity_is_refused_and_nothing_is_fetched() {
    let message = refusal("external_entity.xml", None);
    assert!(message.contains("DOCTYPE"), "{message}");
    assert!(!message.contains("root:"), "{message}");
}

#[test]
fn a_declared_encoding_other_than_utf8_is_refused_by_name() {
    let message =
        refusal_of(b"<?xml version=\"1.0\" encoding=\"windows-1256\"?><r><n><v>1</v></n></r>");
    assert!(message.contains("windows-1256"), "{message}");
}

#[test]
fn a_utf16_document_is_refused_by_name() {
    let text = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-16\"?><r><n><v>1</v></n></r>";
    for (name, bytes) in [
        (
            "little-endian",
            text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        ),
        (
            "big-endian",
            text.encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect::<Vec<u8>>(),
        ),
    ] {
        let message = refusal_of(&bytes);
        assert!(
            message.contains("the XML is UTF-16; only UTF-8 is read"),
            "{name}: {message}"
        );
    }
}

#[test]
fn nesting_beyond_the_limit_is_refused() {
    let text = format!("{}x{}", "<a>".repeat(200), "</a>".repeat(200));
    let message = refusal_of(text.as_bytes());
    assert!(
        message.contains("nested deeper than the limit"),
        "{message}"
    );
}

#[test]
fn too_many_attributes_on_one_element_are_refused() {
    let attributes: String = (0..300).map(|i| format!(" a{i}=\"1\"")).collect();
    let message = refusal_of(format!("<r><n{attributes}/></r>").as_bytes());
    assert!(message.contains("attributes"), "{message}");
}

#[test]
fn malformed_markup_is_refused() {
    refusal_of(b"<r><n><v>1</n></r>");
}
