use super::support::{crlf, refusal};

#[test]
fn malformed_cards_and_calendars_are_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    for (name, content, sentence) in [
        (
            "u.vcf",
            crlf(&["BEGIN:VCARD", "VERSION:3.0", "FN:Open"]),
            "VCARD component begun on line 1",
        ),
        (
            "m.ics",
            crlf(&["BEGIN:VCALENDAR", "BEGIN:VEVENT", "END:VCALENDAR"]),
            "line 3 ends VCALENDAR",
        ),
        (
            "n.vcf",
            crlf(&["BEGIN:VCARD", "this is not a property", "END:VCARD"]),
            "line 2 is not a NAME:value property",
        ),
        ("t.vcf", "hello: world\n".to_owned(), "BEGIN"),
        ("z.vcf", "\n\n".to_owned(), ""),
        (
            "deep.ics",
            format!("BEGIN:VCALENDAR\n{}", "BEGIN:VEVENT\n".repeat(12)),
            "nests components",
        ),
    ] {
        let error = refusal(dir.path(), name, content);
        assert!(
            !error.is_empty() && error.contains(sentence),
            "{name}: {error}"
        );
    }
}

#[test]
fn an_oversized_property_is_refused_but_an_oversized_photo_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let huge = "A".repeat(2 * 1024 * 1024);
    let error = refusal(
        dir.path(),
        "big.vcf",
        format!("BEGIN:VCARD\nVERSION:3.0\nNOTE:{huge}\nEND:VCARD\n"),
    );
    assert!(error.contains("larger than 1024 KiB"), "{error}");
    let rows = super::support::rows(
        dir.path(),
        "photo.vcf",
        format!("BEGIN:VCARD\nVERSION:3.0\nFN:Pic\nPHOTO;ENCODING=b:{huge}\nEND:VCARD\n"),
        None,
    )
    .unwrap();
    assert_eq!(rows[0]["full_name"], "Pic");
}
