use super::support::{crlf, refusal, rows};
use serde_json::{json, Value};

fn card(lines: &[&str]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let lines = [&["BEGIN:VCARD"], lines, &["END:VCARD"]].concat();
    let mut rows = rows(dir.path(), "a.vcf", crlf(&lines), None).unwrap();
    assert_eq!(rows.len(), 1);
    rows.remove(0)
}

#[test]
fn a_property_with_a_kind_or_a_label_is_also_in_other() {
    let row = card(&[
        "item1.TEL:2",
        "item1.X-ABLabel:Boat",
        "TEL;CELL:1",
        "TEL;TYPE=WORK,pref:3",
        "EMAIL;PREF=1:a@x.org",
        "URL;TYPE=home:https://x.org",
        "BDAY;X-APPLE-OMIT-YEAR=1604:1604-03-15",
    ]);
    assert_eq!(row["telephones"], json!(["2", "1", "3"]));
    assert_eq!(row["emails"], json!(["a@x.org"]));
    assert_eq!(row["birthday"], "1604-03-15");
    assert_eq!(
        row["other"],
        "item1.TEL:2\nitem1.X-ABLabel:Boat\nTEL;CELL:1\nTEL;TYPE=WORK,pref:3\nEMAIL;PREF=1:a@x.org\nURL;TYPE=home:https://x.org\nBDAY;X-APPLE-OMIT-YEAR=1604:1604-03-15"
    );
}

#[test]
fn a_property_that_its_column_holds_whole_is_not_repeated() {
    let row = card(&[
        "FN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:J=C3=A9",
        "NOTE;QUOTED-PRINTABLE:a=3Db",
        "N;ENCODING=8BIT:Doe;John;;;",
        "TEL;7BIT:1",
        "ADR:;;1 Main St;Springfield",
    ]);
    assert_eq!(row["full_name"], "Jé");
    assert_eq!(row["note"], "a=b");
    assert_eq!(row["other"], json!(null));
}

#[test]
fn name_parts_without_a_column_and_empty_values_are_in_other() {
    let row = card(&["N:Boss;Ann;;;;Second;III", "TEL:", "ADR:;;"]);
    assert_eq!(row["family_name"], "Boss");
    assert_eq!(row["telephones"], json!(null));
    assert_eq!(row["other"], "N:Boss;Ann;;;;Second;III\nTEL:\nADR:;;");
}

#[test]
fn a_nested_card_is_in_other_and_fills_no_column() {
    let row = card(&[
        "FN:Boss",
        "AGENT:",
        "BEGIN:VCARD",
        "FN:Helper",
        "TEL:555",
        "PHOTO;ENCODING=b:AAAA",
        "END:VCARD",
        "TEL:777",
    ]);
    assert_eq!(row["full_name"], "Boss");
    assert_eq!(row["telephones"], json!(["777"]));
    assert_eq!(
        row["other"],
        "AGENT:\nBEGIN:VCARD\nFN:Helper\nTEL:555\nEND:VCARD"
    );
}

#[test]
fn nested_cards_count_toward_the_size_limit_of_a_contact() {
    let dir = tempfile::tempdir().unwrap();
    let note = format!("NOTE:{}", "a".repeat(1000 * 1024));
    let mut lines = vec!["BEGIN:VCARD", "FN:Boss", "AGENT:", "BEGIN:VCARD"];
    lines.extend(std::iter::repeat_n(note.as_str(), 9));
    lines.extend(["END:VCARD", "END:VCARD"]);
    let refused = refusal(dir.path(), "big.vcf", crlf(&lines));
    assert!(refused.contains("larger than 8 MiB"), "{refused}");
}
