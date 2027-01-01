use crate::common::error_fields::field_text as field;
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, IqlebError, OutputFormat};
use std::path::Path;

fn pdf_with_page_dictionary(page: &str) -> Vec<u8> {
    let content = "BT /F1 12 Tf 1 0 0 1 72 720 Tm (Quarterly totals) Tj ET";
    format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n{page}\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n\
5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n\
trailer << /Root 1 0 R /Size 6 >>\n%%EOF\n",
        content.len()
    )
    .into_bytes()
}

fn page(tail: &str) -> String {
    format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R {tail}")
}

fn refusals(dir: &Path, bytes: &[u8]) -> Vec<IqlebError> {
    let path = dir.join("damaged.pdf");
    std::fs::write(&path, bytes).unwrap();
    let options = options_for(OutputFormat::Docx);
    let converted = convert(&path, &dir.join("out.docx"), &options, |_| {});
    let inspected = inspect(&path, None);
    converted.err().into_iter().chain(inspected.err()).collect()
}

fn assert_damaged(tail: &str, sentence: &str) {
    let dir = tempfile::tempdir().unwrap();
    let errors = refusals(dir.path(), &pdf_with_page_dictionary(&page(tail)));
    assert_eq!(errors.len(), 2, "{tail}: {errors:?}");
    for error in errors {
        assert_eq!(field(&error, "code"), "malformed", "{tail}: {error}");
        assert!(
            field(&error, "detail").contains(sentence),
            "{tail}: {error}"
        );
        assert!(!error.to_string().contains("unsupported"), "{error}");
    }
}

#[test]
fn a_dictionary_key_without_a_value_is_refused_as_a_damaged_file() {
    assert_damaged(
        "/Rotate",
        "the PDF is damaged: a dictionary key has no value",
    );
}

#[test]
fn a_dictionary_that_closes_where_a_value_was_expected_is_refused_as_a_damaged_file() {
    assert_damaged(
        "/Rotate >>",
        "the PDF is damaged: a dictionary closes where a value was expected",
    );
}

#[test]
fn an_unterminated_dictionary_is_refused_as_a_damaged_file() {
    assert_damaged("", "the PDF is damaged: a dictionary is not closed");
}

#[test]
fn an_unterminated_string_in_a_dictionary_is_refused_as_a_damaged_file() {
    assert_damaged(
        "/Title (open >>",
        "the PDF is damaged: a string in a dictionary is not closed",
    );
}

#[test]
fn a_duplicate_dictionary_key_is_refused_as_a_damaged_file() {
    assert_damaged(
        "/Contents 4 0 R >>",
        "the PDF is damaged: a dictionary key appears twice",
    );
}
