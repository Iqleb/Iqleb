use super::support::*;
use iqleb_core::rich_content::DocumentBlock;

fn with_attachment(headers: &str) -> Vec<u8> {
    message(
        "Content-Type: multipart/mixed; boundary=m\n",
        &format!("--m\nContent-Type: text/plain\n\nbody\n--m\n{headers}\n\nQUJDREVGR0g=\n--m--\n"),
    )
}

fn attachment_lines(bytes: Vec<u8>) -> Vec<String> {
    let document = eml(bytes);
    blocks(&document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) if paragraph.list.is_some() => {
                Some(text(paragraph))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn attachments_are_listed_with_name_type_and_size() {
    let lines = attachment_lines(with_attachment(
        "Content-Type: application/pdf; name=\"report.pdf\"\nContent-Disposition: attachment; filename=\"report.pdf\"\nContent-Transfer-Encoding: base64",
    ));
    assert_eq!(lines, vec!["report.pdf — application/pdf — 8 B"]);
}

#[test]
fn the_thunderbird_fixture_lists_its_pdf_and_counts_it() {
    let document = eml(fixture_bytes("thunderbird-multipart.eml"));
    let texts = paragraph_texts(&document);
    assert!(texts.iter().any(|t| t == "Attachments (1)"), "{texts:?}");
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("budget.pdf — application/pdf — ")),
        "{texts:?}"
    );
    assert!(reasons(&document).contains(&"mail-attachments-listed".to_owned()));
    let attachment = document
        .diagnostics
        .iter()
        .find(|d| {
            d.reason
                .as_ref()
                .is_some_and(|r| r.id == "mail-attachments-listed")
        })
        .expect("counted note");
    assert_eq!(
        attachment.reason.as_ref().unwrap().params["count"],
        1u64.into()
    );
}

#[test]
fn attachment_content_is_never_part_of_the_output() {
    let document = eml(with_attachment(
        "Content-Type: text/plain; name=\"notes.txt\"\nContent-Disposition: attachment; filename=\"notes.txt\"\nContent-Transfer-Encoding: base64",
    ));
    let text = all_text(&document);
    assert!(
        !text.contains("ABCDEFGH") && !text.contains("QUJD"),
        "{text}"
    );
    assert!(text.contains("notes.txt — text/plain"), "{text}");
}

#[test]
fn rfc_2231_and_rfc_2047_names_decode() {
    let lines = attachment_lines(with_attachment(
        "Content-Type: application/octet-stream\nContent-Disposition: attachment; filename*0*=utf-8''%D8%AA%D9%82; filename*1*=%D8%B1%D9%8A%D8%B1.txt",
    ));
    assert!(lines[0].starts_with("تقرير.txt — "), "{lines:?}");
    let lines = attachment_lines(with_attachment(
        "Content-Type: application/octet-stream\nContent-Disposition: attachment; filename=\"=?UTF-8?B?2KrZgtix2YrYsQ==?=.txt\"",
    ));
    assert!(lines[0].starts_with("تقرير.txt — "), "{lines:?}");
}

#[test]
fn a_name_cannot_carry_control_characters_or_direction_overrides() {
    let lines = attachment_lines(with_attachment(
        "Content-Type: application/octet-stream\nContent-Disposition: attachment; filename=\"=?utf-8?q?a=0Db=E2=80=AEgpj.exe?=\"",
    ));
    assert!(lines[0].starts_with("a bgpj.exe — "), "{lines:?}");
}

#[test]
fn nested_messages_are_listed_not_opened() {
    let document = eml(message(
        "Content-Type: multipart/mixed; boundary=m\n",
        "--m\nContent-Type: text/plain\n\nforwarded below\n--m\nContent-Type: message/rfc822\n\nFrom: inner@example.com\nSubject: inner subject\n\ninner body\n--m--\n",
    ));
    let text = all_text(&document);
    assert!(
        !text.contains("inner body") && !text.contains("inner subject"),
        "{text}"
    );
    assert!(text.contains("message/rfc822"), "{text}");
}

#[test]
fn inline_images_are_counted() {
    let document = eml(fixture_bytes("apple-mail-inline-image.eml"));
    assert!(all_text(&document).contains("Inline images: 1"));
    assert!(reasons(&document).contains(&"mail-inline-images-counted".to_owned()));
}

#[test]
fn an_image_attachment_without_a_content_id_is_listed() {
    let lines = attachment_lines(with_attachment(
        "Content-Type: image/jpeg; name=\"pic.jpg\"\nContent-Disposition: attachment; filename=\"pic.jpg\"\nContent-Transfer-Encoding: base64",
    ));
    assert_eq!(lines, vec!["pic.jpg — image/jpeg — 8 B"]);
}

#[test]
fn a_long_attachment_list_is_truncated_with_a_count() {
    let mut body = String::from("--m\nContent-Type: text/plain\n\nbody\n");
    for _ in 0..900 {
        body.push_str("--m\nContent-Type: application/zip\nContent-Disposition: attachment; filename=a.zip\n\nx\n");
    }
    body.push_str("--m--\n");
    let document = eml(message(
        "Content-Type: multipart/mixed; boundary=m\n",
        &body,
    ));
    assert!(paragraph_texts(&document)
        .iter()
        .any(|t| t == "Attachments (900)"));
}

#[test]
fn an_attachment_size_excludes_the_line_break_before_the_closing_boundary() {
    for newline in ["\n", "\r\n"] {
        let body = format!(
            "From: a@example.com{newline}Content-Type: multipart/mixed; boundary=m{newline}{newline}--m{newline}Content-Type: application/octet-stream; name=raw.bin{newline}{newline}abc{newline}--m--{newline}"
        );
        assert_eq!(
            attachment_lines(body.into_bytes()),
            vec!["raw.bin — application/octet-stream — 3 B"]
        );
    }
}

#[test]
fn a_blank_attachment_name_is_listed_as_unnamed() {
    let lines = attachment_lines(with_attachment(
        "Content-Type: application/pdf\nContent-Disposition: attachment; filename=\"   \"\nContent-Transfer-Encoding: base64",
    ));
    assert_eq!(lines, vec!["(unnamed) — application/pdf — 8 B"]);
}
