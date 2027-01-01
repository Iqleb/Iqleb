use super::support::*;
use iqleb_core::OutputFormat;

#[test]
fn thunderbird_mail_converts_to_markdown_with_headers_and_attachments() {
    let markdown = convert_fixture("thunderbird-multipart.eml", OutputFormat::Markdown);
    assert!(markdown.starts_with("# Q3 budget"), "{markdown}");
    assert!(markdown.contains("**From:** Alex Morgan"), "{markdown}");
    assert!(markdown.contains("**Cc:** team@example.org"), "{markdown}");
    assert!(
        markdown.contains("the Q3 café budget is attached."),
        "{markdown}"
    );
    assert!(markdown.contains("## Attachments (1)"), "{markdown}");
    assert!(
        markdown.contains("budget.pdf — application/pdf"),
        "{markdown}"
    );
}

#[test]
fn every_fixture_converts_to_every_target() {
    for name in [
        "thunderbird-multipart.eml",
        "apple-mail-inline-image.eml",
        "apple-mail-html-image.eml",
        "gmail-alternative.eml",
        "outlook-html-only.eml",
        "arabic-windows-1256.eml",
        "arabic-utf8.eml",
        "hebrew-windows-1255.eml",
        "mboxrd.mbox",
        "mboxcl2.mbox",
    ] {
        for to in [
            OutputFormat::Markdown,
            OutputFormat::PlainText,
            OutputFormat::Html,
        ] {
            let converted = convert_fixture(name, to);
            assert!(!converted.trim().is_empty(), "{name} {to:?}");
        }
    }
}

#[test]
fn gmail_headers_decode_in_every_target() {
    for to in [
        OutputFormat::Markdown,
        OutputFormat::PlainText,
        OutputFormat::Html,
    ] {
        let output = convert_fixture("gmail-alternative.eml", to);
        assert!(output.contains("Rappel — séminaire"), "{to:?}: {output}");
        assert!(output.contains("Renée Dupont"), "{to:?}: {output}");
    }
}

#[test]
fn arabic_and_hebrew_text_keeps_logical_order_in_plain_text() {
    let arabic = convert_fixture("arabic-windows-1256.eml", OutputFormat::PlainText);
    assert!(arabic.contains("اجتماع الأسبوع"), "{arabic}");
    assert!(
        arabic.contains("نلتقي يوم الأحد في الساعة العاشرة."),
        "{arabic}"
    );
    let hebrew = convert_fixture("hebrew-windows-1255.eml", OutputFormat::PlainText);
    assert!(hebrew.contains("פגישת צוות"), "{hebrew}");
    assert!(
        hebrew.contains("הפגישה תתקיים ביום ראשון בעשר."),
        "{hebrew}"
    );
}

#[test]
fn right_to_left_mail_is_marked_rtl_in_html() {
    let html = convert_fixture("arabic-utf8.eml", OutputFormat::Html);
    assert!(html.contains("dir=\"rtl\""), "{html}");
    assert!(html.contains("ميزانية الربع الثالث"), "{html}");
}

#[test]
fn html_output_is_self_contained_and_inert() {
    let html = convert_fixture("apple-mail-html-image.eml", OutputFormat::Html);
    assert!(html.contains("data:image/png;base64,"), "{html}");
    assert!(html.contains("Content-Security-Policy"), "{html}");
    assert!(!html.contains("src=\"http"), "{html}");
}

#[test]
fn a_mailbox_converts_to_one_output_with_every_message() {
    let text = convert_fixture("mboxrd.mbox", OutputFormat::PlainText);
    for number in 1..=4 {
        assert!(
            text.contains(&format!("Message {number} of 4: Message number {number}")),
            "{text}"
        );
    }
}

#[test]
fn compressed_mail_is_not_registered() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join("inbox.mbox.gz");
    std::fs::write(&input, b"x").expect("write");
    assert!(run(
        &input,
        &directory.path().join("out.md"),
        OutputFormat::Markdown
    )
    .is_err());
}

#[test]
fn mail_has_no_docx_route() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join("a.eml");
    std::fs::write(&input, fixture_bytes("gmail-alternative.eml")).expect("write");
    let output = directory.path().join("a.docx");
    assert!(run(&input, &output, OutputFormat::Docx).is_err());
    assert!(!output.exists());
}
