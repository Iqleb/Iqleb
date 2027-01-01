use crate::common::error_fields::tag_text;

use super::support::{crlf, rows};

#[test]
fn contact_and_calendar_refusals_are_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let open = crlf(&["BEGIN:VCARD", "VERSION:3.0", "FN:Open"]);
    let no_colon = crlf(&["BEGIN:VCARD", "this is not a property", "END:VCARD"]);
    let charset = crlf(&["BEGIN:VCARD", "FN;CHARSET=SHIFT_JIS:x", "END:VCARD"]);
    let huge = "A".repeat(2 * 1024 * 1024);
    let long = format!("BEGIN:VCARD\nVERSION:3.0\nNOTE:{huge}\nEND:VCARD\n");
    let calendar = crlf(&[
        "BEGIN:VCALENDAR",
        "BEGIN:VEVENT",
        "END:VEVENT",
        "END:VCALENDAR",
    ]);
    for (name, content, table) in [
        ("open.vcf", open, None),
        ("n.vcf", no_colon, None),
        ("c.vcf", charset, None),
        ("big.vcf", long, None),
        ("t.ics", calendar.clone(), Some("nosuch")),
        ("i.ics", calendar, Some("9")),
    ] {
        let error = rows(dir.path(), name, content, table).expect_err("should refuse");
        assert_eq!(tag_text(&error), "people-refused", "{name}: {error}");
    }
}
