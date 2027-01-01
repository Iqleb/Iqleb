use super::{read_markup_cancellable, MarkupReadError, MarkupSyntax};

#[test]
fn cancellation_is_observed_while_parsing() {
    let text = "a\n\n".repeat(5_000);
    for syntax in [MarkupSyntax::AsciiDoc, MarkupSyntax::Rst] {
        let error = read_markup_cancellable(&text, syntax, &|| true).unwrap_err();
        assert_eq!(error, MarkupReadError::Cancelled);
        assert_eq!(error.kind(), "cancelled");
    }
}

#[test]
fn a_clear_flag_reads_to_the_end() {
    let text = "a\n\n".repeat(5_000);
    for syntax in [MarkupSyntax::AsciiDoc, MarkupSyntax::Rst] {
        assert!(read_markup_cancellable(&text, syntax, &|| false).is_ok());
    }
}

#[test]
fn links_count_as_work_in_restructuredtext() {
    let target = format!("https://example.org/{}", "target".repeat(330));
    let document =
        |references: usize| format!(".. _a: {target}\n\n{}\n", "a_ b\n".repeat(references));
    let read =
        |references| read_markup_cancellable(&document(references), MarkupSyntax::Rst, &|| false);
    assert!(read(10).is_ok());
    let error = read(140_000).expect_err("over the limit");
    assert!(error.to_string().contains("inline scan work"), "{error}");
}

#[test]
fn links_count_as_work_in_asciidoc() {
    let pieces = "*b* p ".repeat(100);
    let target = "target".repeat(100);
    let link = format!("https://example.org/{target}[{pieces}]\n\n");
    let error = read_markup_cancellable(&link.repeat(3_000), MarkupSyntax::AsciiDoc, &|| false)
        .unwrap_err();
    assert!(error.to_string().contains("inline scan work"), "{error}");
    assert!(read_markup_cancellable(&link, MarkupSyntax::AsciiDoc, &|| false).is_ok());
}
