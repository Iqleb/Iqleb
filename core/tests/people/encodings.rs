use super::support::rows;
use crate::common::options::options_for;
use crate::common::utf16::utf16;

#[test]
fn quoted_printable_utf8_arabic_names_decode() {
    let dir = tempfile::tempdir().unwrap();
    let card = "BEGIN:VCARD\r\nVERSION:2.1\r\nFN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:=D8=A3=D8=AD=\r\n=D9=85=D8=AF\r\nN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:=D8=A3;=D8=AD=D9=85=D8=AF\r\nEND:VCARD\r\n";
    let rows = rows(dir.path(), "q.vcf", card, None).unwrap();
    assert_eq!(rows[0]["full_name"], "أحمد");
    assert_eq!(rows[0]["family_name"], "أ");
    assert_eq!(rows[0]["given_name"], "حمد");
}

#[test]
fn hebrew_and_cjk_names_read_as_utf8_with_a_byte_order_mark() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(
        "BEGIN:VCARD\nVERSION:3.0\nFN:דוד כהן\nN:山田;太郎;;;\nORG:株式会社\nEND:VCARD\nBEGIN:VCARD\nVERSION:3.0\nFN:李小龍\nEND:VCARD\n"
            .as_bytes(),
    );
    let rows = rows(dir.path(), "u.vcf", bytes, None).unwrap();
    assert_eq!(rows[0]["full_name"], "דוד כהן");
    assert_eq!(rows[0]["family_name"], "山田");
    assert_eq!(rows[0]["organization"], "株式会社");
    assert_eq!(rows[1]["full_name"], "李小龍");
}

#[test]
fn utf16_files_with_a_byte_order_mark_read() {
    let dir = tempfile::tempdir().unwrap();
    let text = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:José\r\nEND:VCARD\r\n";
    let bytes = utf16(text, true, true);
    let rows = rows(dir.path(), "w.vcf", bytes, None).unwrap();
    assert_eq!(rows[0]["full_name"], "José");
}

#[test]
fn a_latin1_card_and_a_utf8_card_in_one_file_both_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"BEGIN:VCARD\nVERSION:3.0\nFN:Jos".to_vec();
    bytes.push(0xE9);
    bytes.extend_from_slice(b"\nEND:VCARD\nBEGIN:VCARD\nVERSION:3.0\nFN:Ren\xC3\xA9e\nEND:VCARD\n");
    let rows = rows(dir.path(), "m.vcf", bytes, None).unwrap();
    assert_eq!(rows[0]["full_name"], "José");
    assert_eq!(rows[1]["full_name"], "Renée");
}

#[test]
fn a_declared_latin1_charset_decodes_quoted_printable_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let card = "BEGIN:VCARD\nVERSION:2.1\nFN;CHARSET=ISO-8859-1;ENCODING=QUOTED-PRINTABLE:Jos=E9\nEND:VCARD\n";
    let rows = rows(dir.path(), "l.vcf", card, None).unwrap();
    assert_eq!(rows[0]["full_name"], "José");
}

#[test]
fn a_utf16_calendar_of_todos_offers_and_reads_its_todos() {
    let dir = tempfile::tempdir().unwrap();
    let calendar = utf16(
        "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nSUMMARY:Pay\r\nEND:VTODO\r\nEND:VCALENDAR\r\n",
        true,
        true,
    );
    for table in [None, Some("todos")] {
        let rows = rows(dir.path(), "w.ics", &calendar, table).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["summary"], "Pay");
    }
}

#[test]
fn a_photo_in_a_utf16_card_is_reported_as_not_carried() {
    let dir = tempfile::tempdir().unwrap();
    let card = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ana\r\nPHOTO;ENCODING=b:AAAA\r\nEND:VCARD\r\n";
    let input = crate::common::write_file(dir.path(), "p.vcf", utf16(card, true, true));
    let options = options_for(iqleb_core::OutputFormat::Csv);
    let report = iqleb_core::convert(&input, &dir.path().join("p.csv"), &options, |_| {}).unwrap();
    assert!(report
        .note_details
        .iter()
        .any(|note| note.kind == iqleb_core::NoteKind::EmbeddedBinaryNotCarried));
}

#[test]
fn a_utf16_card_that_is_cut_in_a_character_is_refused_as_damaged_text() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["cut.vcf", "cut.ics"] {
        let mut cut = utf16(&"X-LINE:long enough\r\n".repeat(9_000), true, true);
        cut.pop();
        let error = rows(dir.path(), name, &cut, None).unwrap_err();
        assert!(
            matches!(error, iqleb_core::IqlebError::InvalidData { .. }),
            "{name}: {error:?}"
        );
    }
}
