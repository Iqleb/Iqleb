use super::support::{crlf, rows};
use serde_json::json;

#[test]
fn a_version_3_card_fills_the_documented_columns() {
    let dir = tempfile::tempdir().unwrap();
    let card = crlf(&[
        "BEGIN:VCARD",
        "VERSION:3.0",
        "FN:Ahmad Al-Haddad",
        "N:Al-Haddad;Ahmad;Q.;Dr.;Jr.",
        "EMAIL;TYPE=work:a@x.org",
        "EMAIL:b@y.org",
        "TEL;TYPE=cell:+1 555 0100",
        "ORG:Acme;Sales",
        "TITLE:Engineer",
        "ADR;TYPE=home:;;1 Main St;Springfield;IL;62704;USA",
        "URL:https://example.org",
        "NOTE:one\\ntwo\\, three",
        "BDAY:1985-04-12",
        "X-CUSTOM:kept",
        "END:VCARD",
    ]);
    let rows = rows(dir.path(), "a.vcf", card, None).unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row["full_name"], "Ahmad Al-Haddad");
    assert_eq!(row["family_name"], "Al-Haddad");
    assert_eq!(row["given_name"], "Ahmad");
    assert_eq!(row["additional_names"], "Q.");
    assert_eq!(row["honorific_prefixes"], "Dr.");
    assert_eq!(row["honorific_suffixes"], "Jr.");
    assert_eq!(row["emails"], json!(["a@x.org", "b@y.org"]));
    assert_eq!(row["telephones"], json!(["+1 555 0100"]));
    assert_eq!(row["organization"], "Acme; Sales");
    assert_eq!(row["title"], "Engineer");
    assert_eq!(
        row["addresses"],
        json!(["1 Main St, Springfield, IL, 62704, USA"])
    );
    assert_eq!(row["urls"], json!(["https://example.org"]));
    assert_eq!(row["note"], "one\ntwo, three");
    assert_eq!(row["birthday"], "1985-04-12");
    assert_eq!(
        row["other"],
        "VERSION:3.0\nEMAIL;TYPE=work:a@x.org\nTEL;TYPE=cell:+1 555 0100\nADR;TYPE=home:;;1 Main St;Springfield;IL;62704;USA\nX-CUSTOM:kept"
    );
}

#[test]
fn a_file_of_several_contacts_has_one_row_each_with_folded_lines_unfolded() {
    let dir = tempfile::tempdir().unwrap();
    let cards = crlf(&[
        "BEGIN:VCARD",
        "VERSION:4.0",
        "FN:First",
        "NOTE:a long note that is",
        "  folded across lines",
        "END:VCARD",
        "",
        "BEGIN:VCARD",
        "VERSION:4.0",
        "FN:Second",
        "END:VCARD",
    ]);
    let rows = rows(dir.path(), "b.vcf", cards, None).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["note"], "a long note that is folded across lines");
    assert_eq!(rows[1]["full_name"], "Second");
    assert_eq!(rows[1]["emails"], json!(null));
}

#[test]
fn a_repeated_single_value_property_moves_to_other() {
    let dir = tempfile::tempdir().unwrap();
    let card = crlf(&[
        "BEGIN:VCARD",
        "VERSION:3.0",
        "FN:One",
        "FN:Two",
        "TITLE:Boss",
        "TITLE:Chief",
        "END:VCARD",
    ]);
    let rows = rows(dir.path(), "c.vcf", card, None).unwrap();
    assert_eq!(rows[0]["full_name"], "One");
    assert_eq!(rows[0]["title"], "Boss");
    assert_eq!(rows[0]["other"], "VERSION:3.0\nFN:Two\nTITLE:Chief");
}

#[test]
fn photos_and_keys_are_dropped_and_counted_in_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let card = crlf(&[
        "BEGIN:VCARD",
        "VERSION:3.0",
        "FN:Pic",
        "PHOTO;ENCODING=b;TYPE=JPEG:/9j/4AAQSkZJRgABAQ",
        " AAAQABAAD",
        "item1.KEY;ENCODING=b:AAAA",
        "END:VCARD",
    ]);
    let input = crate::common::write_file(dir.path(), "p.vcf", card);
    let output = dir.path().join("p.json");
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Json,
        ..Default::default()
    };
    let summary = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(
        summary.notes,
        ["Did not carry 2 embedded photo, logo, sound or key properties"]
    );
    let text = std::fs::read_to_string(output).unwrap();
    assert!(!text.contains("9j/4AAQ"));
    assert!(text.contains("\"other\":\"VERSION:3.0\""));
}
