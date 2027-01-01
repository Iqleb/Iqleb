use super::support::*;
use iqleb_core::rich_content::{read_mail_bytes, MailKind, MailReadError};
use iqleb_core::OutputFormat;

#[test]
fn pgp_mime_is_refused_by_name() {
    let (code, message) = refusal(
        message(
            "Content-Type: multipart/encrypted; protocol=\"application/pgp-encrypted\"; boundary=e\n",
            "--e\nContent-Type: application/pgp-encrypted\n\nVersion: 1\n--e\nContent-Type: application/octet-stream\n\n-----BEGIN PGP MESSAGE-----\nabc\n-----END PGP MESSAGE-----\n--e--\n",
        ),
        MailKind::Eml,
    );
    assert_eq!(code, "encrypted");
    assert!(message.contains("PGP/MIME"), "{message}");
}

#[test]
fn smime_enveloped_data_is_refused_by_name() {
    for smime in ["; smime-type=enveloped-data", ""] {
        let (code, message) = refusal(
            message(
                &format!("Content-Type: application/pkcs7-mime{smime}; name=smime.p7m\nContent-Transfer-Encoding: base64\n"),
                "MIIB\n",
            ),
            MailKind::Eml,
        );
        assert_eq!(code, "encrypted");
        assert!(message.contains("S/MIME"), "{message}");
    }
}

#[test]
fn inline_pgp_is_refused_by_name() {
    let (code, message) = refusal(
        message(
            "",
            "hello\n-----BEGIN PGP MESSAGE-----\n\nabc\n-----END PGP MESSAGE-----\n",
        ),
        MailKind::Eml,
    );
    assert_eq!(code, "encrypted");
    assert!(message.contains("OpenPGP"), "{message}");
}

#[test]
fn opaque_smime_signed_data_is_listed_not_unwrapped() {
    let document = eml(message(
        "Content-Type: application/pkcs7-mime; smime-type=signed-data; name=smime.p7m\nContent-Transfer-Encoding: base64\n",
        "MIIB\n",
    ));
    assert!(all_text(&document).contains("smime.p7m — application/pkcs7-mime"));
}

#[test]
fn remote_content_is_removed_and_never_followed() {
    let document = eml(fixture_bytes("outlook-html-only.eml"));
    assert!(!all_text(&document).contains("alert"));
    let hostile = message(
        "Content-Type: text/html\n",
        "<img src=\"http://127.0.0.1:9/x.png\"><iframe src=\"http://127.0.0.1:9\"></iframe><a href=\"javascript:alert(1)\">click</a><a href=\"http://example.com/\">ok</a><p onclick=\"x()\">t</p>",
    );
    let html = convert_bytes("remote.eml", &hostile, OutputFormat::Html).expect("converts");
    assert!(!html.contains("127.0.0.1"), "{html}");
    assert!(!html.contains("javascript:"), "{html}");
    assert!(!html.contains("onclick"), "{html}");
    assert!(html.contains("Content-Security-Policy"), "{html}");
}

#[test]
fn output_links_stay_inert() {
    let html = convert_fixture("gmail-alternative.eml", OutputFormat::Html);
    assert!(!html.contains("<script"), "{html}");
}

#[test]
fn a_cancelled_read_stops() {
    let error = read_mail_bytes(
        &fixture_bytes("thunderbird-multipart.eml"),
        MailKind::Eml,
        &|| true,
    )
    .expect_err("cancelled");
    assert_eq!(error, MailReadError::Cancelled);
}

#[test]
fn binary_garbage_is_refused_not_a_panic() {
    for bytes in [
        vec![0u8; 100],
        vec![0xFF; 4096],
        b"".to_vec(),
        b"\r\n\r\n".to_vec(),
    ] {
        let _ = read_mail_bytes(&bytes, MailKind::Eml, &|| false);
        let _ = read_mail_bytes(&bytes, MailKind::Mbox, &|| false);
    }
}

#[test]
fn inline_pgp_after_a_long_preamble_is_still_refused() {
    let body = format!(
        "{}\n-----BEGIN PGP MESSAGE-----\n\nabc\n",
        "preamble line\n".repeat(1_000)
    );
    let (code, _) = refusal(message("", &body), MailKind::Eml);
    assert_eq!(code, "encrypted");
}
