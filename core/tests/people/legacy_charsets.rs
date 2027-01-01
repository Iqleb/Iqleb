use super::support::{refusal, rows};
use std::path::PathBuf;

const CARRIED: [&str; 22] = [
    "iso-8859-2",
    "iso-8859-3",
    "iso-8859-4",
    "iso-8859-5",
    "iso-8859-6",
    "iso-8859-7",
    "iso-8859-8",
    "iso-8859-9",
    "iso-8859-10",
    "iso-8859-11",
    "iso-8859-13",
    "iso-8859-14",
    "iso-8859-15",
    "iso-8859-16",
    "windows-1250",
    "windows-1251",
    "windows-1253",
    "windows-1254",
    "windows-1255",
    "windows-1256",
    "windows-1257",
    "windows-874",
];

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/people-charsets")
        .join(name);
    std::fs::read(path).unwrap()
}

#[test]
fn every_carried_set_decodes_to_its_utf8_twin() {
    for label in CARRIED {
        let dir = tempfile::tempdir().unwrap();
        let legacy = rows(dir.path(), "a.vcf", fixture(&format!("{label}.vcf")), None).unwrap();
        let twin = rows(
            dir.path(),
            "b.vcf",
            fixture(&format!("{label}.utf8.vcf")),
            None,
        )
        .unwrap();
        assert_eq!(legacy, twin, "{label}");
        assert_eq!(legacy[0]["full_name"].as_str().unwrap().chars().count(), 8);
    }
}

#[test]
fn labels_are_matched_case_insensitively_with_common_aliases() {
    for label in [
        "windows-1255",
        "WINDOWS-1255",
        "cp1255",
        "Windows-1255 ",
        "ISO-8859-8",
        "iso8859-8",
        "ISO_8859-8",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut card = b"BEGIN:VCARD\nVERSION:2.1\nFN;CHARSET=".to_vec();
        card.extend_from_slice(label.as_bytes());
        card.extend_from_slice(b":\xE3\xE5\xE3\nEND:VCARD\n");
        let rows = rows(dir.path(), "h.vcf", card, None).unwrap();
        assert_eq!(rows[0]["full_name"], "דוד", "{label}");
    }
}

#[test]
fn a_windows_1256_quoted_printable_arabic_name_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let card = "BEGIN:VCARD\nVERSION:2.1\nFN;CHARSET=WINDOWS-1256;ENCODING=QUOTED-PRINTABLE:=C3=CD=E3=CF\nEND:VCARD\n";
    let rows = rows(dir.path(), "a.vcf", card, None).unwrap();
    assert_eq!(rows[0]["full_name"], "أحمد");
}

#[test]
fn an_iso_8859_6_arabic_name_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let card = b"BEGIN:VCARD\nVERSION:2.1\nFN;CHARSET=ISO-8859-6:\xC3\xCD\xE5\xCF\nEND:VCARD\n";
    let rows = rows(dir.path(), "a.vcf", card, None).unwrap();
    assert_eq!(rows[0]["full_name"], "أحمد");
}

#[test]
fn an_unassigned_byte_becomes_the_replacement_character() {
    let dir = tempfile::tempdir().unwrap();
    let card = b"BEGIN:VCARD\nVERSION:2.1\nFN;CHARSET=ISO-8859-6:a\xA1b\nEND:VCARD\n";
    let rows = rows(dir.path(), "a.vcf", card, None).unwrap();
    assert_eq!(rows[0]["full_name"], "a\u{FFFD}b");
}

#[test]
fn an_icalendar_summary_honours_a_declared_windows_1255_set() {
    let dir = tempfile::tempdir().unwrap();
    let ics = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY;CHARSET=WINDOWS-1255:\xE3\xE5\xE3\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let rows = rows(dir.path(), "h.ics", ics, None).unwrap();
    assert_eq!(rows[0]["summary"], "דוד");
}

#[test]
fn shift_jis_gbk_and_big5_are_refused_by_name() {
    for label in ["SHIFT_JIS", "Shift_JIS", "GBK", "GB2312", "BIG5", "Big5"] {
        let dir = tempfile::tempdir().unwrap();
        let card = format!("BEGIN:VCARD\nVERSION:2.1\nFN;CHARSET={label}:abc\nEND:VCARD\n");
        let error = refusal(dir.path(), "m.vcf", card);
        assert!(error.contains(label), "{error}");
        assert!(error.contains("save the file as UTF-8"), "{error}");
    }
}

#[test]
fn every_windows_set_answers_to_its_cp_alias() {
    for number in [874, 1250, 1251, 1253, 1254, 1255, 1256, 1257] {
        let decode = |label: String| {
            let dir = tempfile::tempdir().unwrap();
            let mut card = format!("BEGIN:VCARD\nVERSION:2.1\nFN;CHARSET={label}:").into_bytes();
            card.extend_from_slice(b"\xE0\xE1\xE2\nEND:VCARD\n");
            rows(dir.path(), "c.vcf", card, None).unwrap()
        };
        assert_eq!(
            decode(format!("cp{number}")),
            decode(format!("windows-{number}")),
            "{number}"
        );
    }
}
