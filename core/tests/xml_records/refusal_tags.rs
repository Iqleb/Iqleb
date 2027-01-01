use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat, SheetSelector};
use std::path::Path;

use super::support::{fixture, write};

fn refused(input: &Path, sheet: Option<SheetSelector>) -> IqlebError {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet,
        ..Default::default()
    };
    convert(input, &input.with_extension("csv"), &options, |_| {}).expect_err("must be refused")
}

fn assert_ours(error: &IqlebError, fragment: &str) {
    assert!(error.to_string().contains(fragment), "{error}");
    let tag = error
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value);
    assert_eq!(tag.as_deref(), Some("xml-records-refused"), "{error}");
}

#[test]
fn a_markup_refusal_with_a_byte_position_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let doctype = refused(&fixture("entity_expansion.xml"), None);
    assert_ours(&doctype, "DOCTYPE");
    let custom = write(dir.path(), "custom.xml", "<r><n><v>&secret;</v></n></r>");
    assert_ours(&refused(&custom, None), "predefined entities");
}

#[test]
fn a_document_without_a_root_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "bare.xml", "<?xml version=\"1.0\"?>");
    assert_ours(&refused(&input, None), "no root element");
}

#[test]
fn a_root_with_no_records_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "empty.xml", "<r/>");
    assert_ours(&refused(&input, None), "no element below the root");
}

#[test]
fn a_record_choice_that_cannot_be_made_is_tagged_as_ours() {
    let two_kinds = fixture("two_kinds.xml");
    assert_ours(&refused(&two_kinds, None), "name the record element");
    assert_ours(
        &refused(&two_kinds, Some(SheetSelector::Name("zzz".into()))),
        "no 'zzz' record element",
    );
    assert_ours(
        &refused(&two_kinds, Some(SheetSelector::Index(9))),
        "out of range",
    );
}

#[test]
fn records_with_too_many_columns_or_nothing_to_read_are_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let children: String = (0..2100).map(|i| format!("<c{i}>1</c{i}>")).collect();
    let wide = write(
        dir.path(),
        "columns.xml",
        &format!("<r><n>{children}</n></r>"),
    );
    assert_ours(&refused(&wide, None), "distinct columns");
    let hollow = write(dir.path(), "hollow.xml", "<r><n/><n/></r>");
    assert_ours(&refused(&hollow, None), "carry no attributes");
}
