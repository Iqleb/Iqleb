use super::support::*;
use crate::common::convert_to;
use crate::common::packages::zip_part;
use iqleb_core::OutputFormat;

#[test]
fn document_properties_are_read_from_meta_xml() {
    let mut package = Package::body("", "<text:p>x</text:p>");
    package.meta = Some(meta(
        "<dc:title>Report</dc:title><dc:subject>Quarterly</dc:subject><dc:description>About things</dc:description><dc:language>ar-SA</dc:language><meta:keyword>one</meta:keyword><meta:keyword>two</meta:keyword><meta:initial-creator>Ada</meta:initial-creator><dc:creator>Grace</dc:creator>",
    ));
    let document = package.read().expect("read");
    let metadata = &document.metadata;
    assert_eq!(metadata.title.as_deref(), Some("Report"));
    assert_eq!(metadata.subject.as_deref(), Some("Quarterly"));
    assert_eq!(metadata.description.as_deref(), Some("About things"));
    assert_eq!(metadata.language.as_deref(), Some("ar-SA"));
    assert_eq!(metadata.keywords, ["one", "two"]);
    assert_eq!(metadata.authors, ["Ada"]);
}

#[test]
fn a_document_without_meta_xml_has_empty_metadata() {
    let document = read_body("<text:p>x</text:p>");
    assert_eq!(document.metadata, Default::default());
}

#[test]
fn a_keyword_with_a_comma_keeps_its_text_in_word() {
    let mut package = Package::body("", "<text:p>x</text:p>");
    package.meta = Some(meta(
        "<meta:keyword>Fiction, Historical</meta:keyword><meta:keyword>war</meta:keyword>",
    ));
    let directory = tempfile::tempdir().unwrap();
    let output = convert_to(&package.write(directory.path()), OutputFormat::Docx);
    let properties = zip_part(&output, "docProps/core.xml");
    assert!(
        properties.contains("<cp:keywords>Fiction, Historical, war</cp:keywords>"),
        "{properties}"
    );
}
