use crate::common::reason_locales::assert_reasons;

use std::collections::BTreeSet;

use iqleb_core::rich_content::{diagnostic_reason_ids, read_mail_bytes, MailKind};

fn read(bytes: &[u8], kind: MailKind) -> iqleb_core::rich_content::Document {
    read_mail_bytes(bytes, kind, &|| false)
        .expect("mail reads")
        .document
}

#[test]
fn every_mail_reason_has_matching_locale_text() {
    let mut seen = BTreeSet::new();
    let attachment = read(
        b"From: a@x\nContent-Type: multipart/signed; boundary=s\n\n--s\nContent-Type: multipart/mixed; boundary=m\n\n--m\nContent-Type: text/plain\n\nx\n--m\nContent-Type: image/png\nContent-ID: <i>\n\n\n--m\nContent-Type: application/pdf\nContent-Disposition: attachment; filename=a.pdf\n\nQQ==\n--m--\n--s\nContent-Type: application/pgp-signature\n\nsig\n--s--\n",
        MailKind::Eml,
    );
    assert_reasons(&attachment.diagnostics, &mut seen);
    let ends_early = read(
        b"From: a@x\nContent-Type: multipart/mixed; boundary=m\n\n--m\n\nx\n",
        MailKind::Eml,
    );
    assert_reasons(&ends_early.diagnostics, &mut seen);
    let unknown_encoding = read(
        b"From: a@x\nContent-Transfer-Encoding: x-gzip64\n\nx\n",
        MailKind::Eml,
    );
    assert_reasons(&unknown_encoding.diagnostics, &mut seen);
    let header = read(b"From: a@x\nbroken line\n\nbody\n", MailKind::Eml);
    assert_reasons(&header.diagnostics, &mut seen);
    let assumed = read(b"From: a@x\n\ncaf\xE9\n", MailKind::Eml);
    assert_reasons(&assumed.diagnostics, &mut seen);
    let invalid = read(
        b"From: a@x\nContent-Type: text/plain; charset=utf-8\n\na\xFF\n",
        MailKind::Eml,
    );
    assert_reasons(&invalid.diagnostics, &mut seen);
    let unsupported = read(
        b"From: a@x\nContent-Type: text/plain; charset=x-unknown\n\nok \xC4\xE3\n",
        MailKind::Eml,
    );
    assert_reasons(&unsupported.diagnostics, &mut seen);
    let unreadable = read(
        b"From a@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nContent-Type: multipart/encrypted; boundary=e\n\n--e\n\nx\n--e--\n\nFrom a@x Mon Oct 26 10:00:00 2026\nFrom: a@x\n\nreadable\n",
        MailKind::Mbox,
    );
    assert_reasons(&unreadable.diagnostics, &mut seen);
    let missing: Vec<_> = diagnostic_reason_ids()
        .into_iter()
        .filter(|id| id.starts_with("mail-") && !seen.contains(*id))
        .collect();
    assert!(missing.is_empty(), "uncovered ids: {missing:?}");
}
