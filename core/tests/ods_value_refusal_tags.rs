use crate::common::error_fields::tag;
use crate::common::ods_book::{document, stored};
use crate::common::options::options_for;
use iqleb_core::{convert, IqlebError, OutputFormat};

fn refused(content: &[u8]) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let book = stored(dir.path(), "book.ods", content);
    let options = options_for(OutputFormat::Jsonl);
    convert(&book, &dir.path().join("o.jsonl"), &options, |_| {}).expect_err("must be refused")
}

#[test]
fn a_boolean_value_with_no_accepted_spelling_is_tagged_as_ours() {
    let content = document(
        r#"<table:table table:name="S"><table:table-row><table:table-cell office:value-type="string"><text:p>v</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell office:value-type="boolean" office:boolean-value="yes"><text:p>x</text:p></table:table-cell></table:table-row></table:table>"#,
    );
    let error = refused(content.as_bytes());
    assert!(
        error.to_string().contains("office:boolean-value"),
        "{error}"
    );
    assert_eq!(tag(&error).as_deref(), Some("ods-refused"), "{error}");
}

#[test]
fn an_empty_or_non_xml_content_part_is_tagged_as_ours() {
    for content in [&b""[..], &b"not xml at all"[..]] {
        let error = refused(content);
        assert!(
            error.to_string().contains("content.xml: the part is"),
            "{error}"
        );
        assert_eq!(tag(&error).as_deref(), Some("ods-refused"), "{error}");
    }
}
