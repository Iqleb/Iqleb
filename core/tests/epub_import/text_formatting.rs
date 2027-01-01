use super::support::*;
use iqleb_core::rich_content::{DiagnosticAction, DiagnosticCode, Document, FidelityImpact};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use tempfile::TempDir;

fn formatting_notes(document: &Document) -> Vec<&str> {
    document
        .diagnostics
        .iter()
        .filter(|note| note.construct == "text formatting")
        .map(|note| note.message.as_str())
        .collect()
}

#[test]
fn struck_out_raised_and_lowered_text_is_kept_plain_with_one_counted_note() {
    let document = read_book(&[
        "<p>Price <s>90</s> 45 euro. 10<sup>6</sup> cells</p>",
        "<p>H<sub>2</sub>O <del>old</del> <strike>older</strike></p>",
    ]);
    assert_eq!(
        paragraph_texts(&document),
        ["Price 90 45 euro. 106 cells", "H2O old older"]
    );
    assert_eq!(
        formatting_notes(&document),
        ["5 piece(s) of struck-out, superscript or subscript text were kept as plain text."]
    );
    let note = &document.diagnostics[0];
    assert_eq!(note.code, DiagnosticCode::UnsupportedContent);
    assert_eq!(note.action, DiagnosticAction::Normalized);
    assert_eq!(note.fidelity_impact, FidelityImpact::Minor);
}

#[test]
fn each_element_raises_the_note_on_its_own() {
    for name in ["s", "strike", "del", "sup", "sub", "SUP"] {
        let document = read_book(&[&format!("<p>a<{name}>b</{name}>c</p>")]);
        assert_eq!(paragraph_texts(&document), ["abc"], "{name}");
        assert_eq!(formatting_notes(&document).len(), 1, "{name}");
    }
}

#[test]
fn a_book_without_such_text_raises_no_formatting_note() {
    let document =
        read_book(&["<p><em>a</em> <strong>b</strong> <u>c</u> <ins>d</ins> <small>e</small></p>"]);
    assert!(formatting_notes(&document).is_empty());
}

#[test]
fn fail_on_loss_refuses_a_book_whose_text_formatting_is_lost() {
    let dir = TempDir::new().expect("tempdir");
    for (body, refused) in [
        ("<p>10<sup>6</sup> cells</p>", true),
        ("<p>106 cells</p>", false),
    ] {
        let path = write(dir.path(), "book.epub", &book(&[body]));
        let output = dir.path().join(format!("{refused}.docx"));
        let options = ConvertOptions {
            to: OutputFormat::Docx,
            fail_on_loss: true,
            ..ConvertOptions::default()
        };
        let result = convert(&path, &output, &options, |_| {});
        assert_eq!(
            matches!(result, Err(IqlebError::FidelityLoss { .. })),
            refused,
            "{result:?}"
        );
        assert_eq!(output.exists(), !refused);
    }
}
