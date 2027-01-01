use super::support::*;
use iqleb_core::rich_content::{DocumentBlock, MailKind};

fn multipart(kind: &str, body: &str) -> Vec<u8> {
    message(
        &format!("MIME-Version: 1.0\nContent-Type: multipart/{kind}; boundary=\"b\"\n"),
        body,
    )
}

#[test]
fn alternative_prefers_the_plain_text_part() {
    let document = eml(multipart(
        "alternative",
        "--b\nContent-Type: text/plain\n\nplain version\n--b\nContent-Type: text/html\n\n<p>html version</p>\n--b--\n",
    ));
    let text = all_text(&document);
    assert!(
        text.contains("plain version") && !text.contains("html version"),
        "{text}"
    );
}

#[test]
fn alternative_uses_html_when_there_is_no_plain_part() {
    let document = eml(multipart(
        "alternative",
        "--b\nContent-Type: text/html\n\n<p>html <b>only</b></p>\n--b--\n",
    ));
    assert!(all_text(&document).contains("html only"));
}

#[test]
fn alternative_skips_a_blank_plain_part() {
    let document = eml(multipart(
        "alternative",
        "--b\nContent-Type: text/plain\n\n \n--b\nContent-Type: text/html\n\n<p>the real content</p>\n--b--\n",
    ));
    assert!(all_text(&document).contains("the real content"));
}

#[test]
fn alternative_skips_a_plain_part_without_a_visible_character() {
    for (charset, blank) in [
        ("utf-8", "=C2=A0\n"),
        (
            "utf-8",
            "=E2=80=8B=E2=80=8C=E2=80=8D=E2=81=A0=EF=BB=BF=C2=AD=CD=8F",
        ),
        ("iso-8859-1", "=A0 =A0"),
        ("utf-16le", "=20=00=0A=00"),
    ] {
        let shown = |plain: &str| {
            all_text(&eml(multipart(
                "alternative",
                &format!("--b\nContent-Type: text/plain; charset={charset}\nContent-Transfer-Encoding: quoted-printable\n\n{plain}\n--b\nContent-Type: text/html\n\n<p>the real content</p>\n--b--\n"),
            )))
        };
        assert!(
            shown(blank).contains("the real content"),
            "{charset} {blank}"
        );
        let letter = if charset == "utf-16le" { "a=00" } else { "a" };
        assert!(!shown(&format!("{letter}{blank}")).contains("the real content"));
    }
}

#[test]
fn html_only_mail_is_read_through_the_html_reader() {
    let document = eml(fixture_bytes("outlook-html-only.eml"));
    let text = all_text(&document);
    assert!(text.contains("Dear customer,"), "{text}");
    assert!(!text.contains("alert"), "{text}");
    assert!(!text.contains("MsoNormal"), "{text}");
    let constructs: Vec<_> = document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect();
    assert!(constructs.contains(&"scripts"), "{constructs:?}");
}

#[test]
fn mixed_text_parts_are_read_in_order() {
    let document = eml(multipart(
        "mixed",
        "--b\nContent-Type: text/plain\n\nfirst\n--b\nContent-Type: text/plain\n\nsecond\n--b--\n",
    ));
    let texts = paragraph_texts(&document);
    assert!(texts.iter().position(|t| t == "first") < texts.iter().position(|t| t == "second"));
}

#[test]
fn a_part_without_a_content_type_is_plain_text() {
    let document = eml(multipart("mixed", "--b\n\nbare part\n--b--\n"));
    assert!(all_text(&document).contains("bare part"));
}

#[test]
fn an_unterminated_multipart_reads_to_the_end() {
    let document = eml(multipart(
        "mixed",
        "--b\nContent-Type: text/plain\n\nno closing boundary\n",
    ));
    assert!(all_text(&document).contains("no closing boundary"));
}

#[test]
fn preamble_and_epilogue_are_ignored() {
    let document = eml(multipart(
        "mixed",
        "this is the preamble\n--b\nContent-Type: text/plain\n\nthe body\n--b--\nthis is the epilogue\n",
    ));
    let text = all_text(&document);
    assert!(text.contains("the body"));
    assert!(
        !text.contains("preamble") && !text.contains("epilogue"),
        "{text}"
    );
}

#[test]
fn a_boundary_prefix_inside_text_is_not_a_delimiter() {
    let document = eml(multipart(
        "mixed",
        "--b\nContent-Type: text/plain\n\nbefore\n--bogus line\nafter\n--b--\n",
    ));
    assert!(all_text(&document).contains("before\n--bogus line\nafter"));
}

#[test]
fn signed_messages_show_their_content_and_note_the_signature() {
    let document = eml(message(
        "Content-Type: multipart/signed; protocol=\"application/pgp-signature\"; boundary=\"s\"\n",
        "--s\nContent-Type: text/plain\n\nsigned words\n--s\nContent-Type: application/pgp-signature\n\n-----BEGIN PGP SIGNATURE-----\nabc\n-----END PGP SIGNATURE-----\n--s--\n",
    ));
    let text = all_text(&document);
    assert!(text.contains("signed words"), "{text}");
    assert!(!text.contains("BEGIN PGP SIGNATURE"), "{text}");
    assert!(reasons(&document).contains(&"mail-signature-not-verified".to_owned()));
}

#[test]
fn a_clear_signed_body_is_shown_as_text() {
    let document = eml(message(
        "",
        "-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA256\n\nreadable\n-----BEGIN PGP SIGNATURE-----\nabc\n-----END PGP SIGNATURE-----\n",
    ));
    assert!(all_text(&document).contains("readable"));
}

#[test]
fn related_inline_images_embed_into_the_html_body() {
    let document = eml(fixture_bytes("apple-mail-html-image.eml"));
    assert_eq!(document.media.len(), 1);
    let html = convert_fixture("apple-mail-html-image.eml", iqleb_core::OutputFormat::Html);
    assert!(html.contains("data:image/png;base64,"), "{html}");
    assert!(!html.contains("cid:"), "{html}");
}

#[test]
fn an_alternative_with_plain_text_keeps_the_plain_part_and_counts_the_inline_image() {
    let document = eml(fixture_bytes("apple-mail-inline-image.eml"));
    assert!(document.media.is_empty());
    assert!(all_text(&document).contains("Here is the photo."));
    assert!(all_text(&document).contains("Inline images: 1"));
}

#[test]
fn only_images_the_html_body_references_are_embedded() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let document = eml(multipart(
        "related",
        &format!("--b\nContent-Type: text/html\n\n<p>a</p><img src=\"cid:One\"><img src=\"cid:missing\">\n--b\nContent-Type: image/png\nContent-ID: <one>\nContent-Transfer-Encoding: base64\n\n{png}\n--b--\n"),
    ));
    let images = blocks(&document)
        .iter()
        .filter(|block| matches!(block, DocumentBlock::Image(_)))
        .count();
    assert_eq!(images, 1);
    assert!(reasons(&document).contains(&"mail-inline-images-counted".to_owned()));
}

#[test]
fn media_ids_stay_unique_across_the_messages_of_a_mailbox() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let one = format!("From a@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nContent-Type: text/html\n\n<img src=\"data:image/png;base64,{png}\">\n\n");
    let mut mailbox = one.clone();
    mailbox.push_str(&one.replace("a@x", "b@x"));
    let document = mbox(mailbox);
    assert_eq!(document.media.len(), 2);
}

#[test]
fn a_multipart_without_a_boundary_is_refused() {
    let (code, message) = refusal(
        message("Content-Type: multipart/mixed\n", "body\n"),
        MailKind::Eml,
    );
    assert_eq!(code, "malformed");
    assert!(message.contains("boundary"), "{message}");
}

#[test]
fn a_boundary_that_never_occurs_is_refused() {
    let (code, message) = refusal(
        message(
            "Content-Type: multipart/mixed; boundary=zzz\n",
            "--other\n\nbody\n",
        ),
        MailKind::Eml,
    );
    assert_eq!(code, "malformed");
    assert!(message.contains("does not occur"), "{message}");
}

#[test]
fn an_oversized_boundary_is_refused() {
    let (code, _) = refusal(
        message(
            &format!(
                "Content-Type: multipart/mixed; boundary={}\n",
                "b".repeat(300)
            ),
            "body\n",
        ),
        MailKind::Eml,
    );
    assert_eq!(code, "malformed");
}

#[test]
fn text_that_merely_says_cid_is_not_rewritten() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let document = eml(multipart(
        "related",
        &format!("--b\nContent-Type: text/html\n\n<p>the id is cid:a and decid:a</p>\n--b\nContent-Type: image/png\nContent-ID: <a>\nContent-Transfer-Encoding: base64\n\n{png}\n--b--\n"),
    ));
    let text = all_text(&document);
    assert!(text.contains("the id is cid:a and decid:a"), "{text}");
}

#[test]
fn repeated_cid_references_stay_within_the_embedding_budget() {
    let image = vec![0x89u8; 200_000];
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0".to_vec();
    png.extend_from_slice(&image);
    let encoded = {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in png.chunks(3) {
            let v = chunk
                .iter()
                .enumerate()
                .fold(0u32, |acc, (i, &b)| acc | u32::from(b) << (16 - 8 * i));
            for i in 0..4 {
                out.push(if i <= chunk.len() {
                    A[(v >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        out
    };
    let mut body = format!("--b\nContent-Type: image/png\nContent-ID: <a>\nContent-Transfer-Encoding: base64\n\n{encoded}\n");
    for _ in 0..400 {
        body.push_str("--b\nContent-Type: text/html\n\n");
        body.push_str(&"<img src=\"cid:a\">".repeat(20));
        body.push('\n');
    }
    body.push_str("--b--\n");
    let document = eml(multipart("related", &body));
    let embedded: usize = document.media.values().map(|media| media.bytes.len()).sum();
    assert!(embedded <= 32 * 1024 * 1024, "{embedded}");
}

#[test]
fn a_boundary_of_the_longest_allowed_length_is_accepted() {
    let boundary = "b".repeat(200);
    let document = eml(message(
        &format!("Content-Type: multipart/mixed; boundary={boundary}\n"),
        &format!("--{boundary}\nContent-Type: text/plain\n\nlong boundary body\n--{boundary}--\n"),
    ));
    assert!(all_text(&document).contains("long boundary body"));
}

#[test]
fn transport_padding_after_a_boundary_is_ignored() {
    let document = eml(multipart(
        "mixed",
        "--b\t\nContent-Type: text/plain\n\nfirst\n--b \t\nContent-Type: text/plain\n\nsecond\n--b--\t \nepilogue\n",
    ));
    let text = all_text(&document);
    assert!(
        text.contains("first") && text.contains("second") && !text.contains("epilogue"),
        "{text}"
    );
}

#[test]
fn an_inline_image_declared_as_image_jpg_is_embedded() {
    let jpeg = "/9j/wAALCAABAAEBAREA/9k=";
    let document = eml(multipart(
        "related",
        &format!("--b\nContent-Type: text/html\n\n<p>a</p><img src=\"cid:one\">\n--b\nContent-Type: image/jpg\nContent-ID: <one>\nContent-Transfer-Encoding: base64\n\n{jpeg}\n--b--\n"),
    ));
    let images = blocks(&document)
        .iter()
        .filter(|block| matches!(block, DocumentBlock::Image(_)))
        .count();
    assert_eq!(images, 1);
}
