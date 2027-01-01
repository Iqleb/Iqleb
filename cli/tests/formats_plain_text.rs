use crate::common::{formats_json, run_args, stdout_of};

pub(crate) fn format_entry(name: &str) -> serde_json::Value {
    formats_json()["formats"]
        .as_array()
        .expect("formats")
        .iter()
        .find(|entry| entry["canonicalFormat"] == name)
        .unwrap_or_else(|| panic!("{name} is not in the catalog"))
        .clone()
}

#[test]
fn formats_json_lists_the_plain_text_document_beside_tabular_txt() {
    let plain = format_entry("plain-text");
    assert_eq!(plain["family"], "document");
    assert_eq!(plain["acceptedExtensions"], serde_json::json!(["txt"]));
    assert_eq!(
        plain["allowedOutputs"],
        serde_json::json!(["docx", "markdown", "html", "epub", "odt"])
    );
    assert_eq!(plain["inspectionOnly"], false);
    assert_eq!(plain["inputOnly"], false);
    assert_eq!(plain["supportsCompression"], true);
    let tabular = format_entry("txt");
    assert_eq!(tabular["family"], "tabular");
    assert_eq!(tabular["acceptedExtensions"], serde_json::json!(["txt"]));
}

#[test]
fn formats_text_lists_the_plain_text_document_row() {
    let output = run_args(&["formats"]);
    let text = stdout_of(&output);
    let row = text
        .lines()
        .find(|line| line.starts_with("plain-text"))
        .expect("plain-text row");
    assert!(row.contains("document"), "{row}");
    assert!(row.contains("txt"), "{row}");
    assert!(row.ends_with("docx, markdown, html, epub, odt"), "{row}");
}
