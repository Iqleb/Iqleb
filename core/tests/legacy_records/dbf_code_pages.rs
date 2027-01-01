use super::support::*;
use iqleb_core::{CodePage, CsvOptions, InputEncoding};

fn one_text_row(driver: u8, bytes: &[u8]) -> Vec<u8> {
    let fields = [field("TXT", b'C', 12, 0)];
    table(0x03, driver, &fields, &[record(0x20, &[pad(bytes, 12)])])
}

#[test]
fn the_language_driver_byte_selects_the_code_page() {
    let dir = tempfile::tempdir().unwrap();
    for (driver, bytes, expected) in [
        (0x01u8, &[0x82u8, 0x94][..], "éö"),
        (0x02, &[0xD5, 0x9B][..], "ıø"),
        (0x03, &[0x80, 0xE9][..], "€é"),
        (0x7D, &[0xE0, 0xE1, 0xE2][..], "אבג"),
        (0x7E, &[0xC7, 0xE1, 0xE3][..], "الم"),
        (0xC9, &[0xCF, 0xF0][..], "Пр"),
    ] {
        let path = write(dir.path(), "pages.dbf", &one_text_row(driver, bytes));
        assert_eq!(
            dbf_csv(&path),
            format!("TXT\n{expected}\n"),
            "driver {driver:#04x}"
        );
    }
}

#[test]
fn an_unknown_language_driver_refuses_by_name_unless_an_encoding_is_given() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "odd.dbf", &one_text_row(0x00, &[0x82]));
    let message = refusal(&path, &CsvOptions::default());
    assert!(message.contains("0x00"), "{message}");
    assert!(message.contains("--input-encoding"), "{message}");
    for (encoding, expected) in [
        (InputEncoding::CodePage(CodePage::Cp437), "é"),
        (InputEncoding::CodePage(CodePage::Cp862), "ג"),
        (InputEncoding::CodePage(CodePage::Cp720), "é"),
        (InputEncoding::Windows1252, "‚"),
    ] {
        let csv = CsvOptions {
            encoding: Some(encoding),
            ..Default::default()
        };
        assert_eq!(
            to_csv(&path, &csv).unwrap(),
            format!("TXT\n{expected}\n"),
            "{encoding}"
        );
    }
}

#[test]
fn utf8_text_reads_with_an_explicit_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "u.dbf", &one_text_row(0x00, "Zoë".as_bytes()));
    let csv = CsvOptions {
        encoding: Some(InputEncoding::Utf8),
        ..Default::default()
    };
    assert_eq!(to_csv(&path, &csv).unwrap(), "TXT\nZoë\n");
}

#[test]
fn utf16_is_refused_for_a_dbase_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "u.dbf", &one_text_row(0x03, b"x"));
    let csv = CsvOptions {
        encoding: Some(InputEncoding::Utf16Le),
        ..Default::default()
    };
    assert!(refusal(&path, &csv).contains("UTF-16"));
}

#[test]
fn every_mapped_driver_byte_reads_like_its_named_encoding() {
    use iqleb_core::CodePage as P;
    let pages = |page: P| Some(InputEncoding::CodePage(page));
    let mapped: Vec<(u8, Option<InputEncoding>)> = [
        (
            &[0x01u8, 0x09, 0x0B, 0x0D, 0x0F, 0x11, 0x15, 0x18, 0x19, 0x1B][..],
            pages(P::Cp437),
        ),
        (
            &[0x02, 0x0A, 0x0E, 0x10, 0x12, 0x14, 0x16, 0x1D, 0x25, 0x37][..],
            pages(P::Cp850),
        ),
        (
            &[0x03, 0x57, 0x58, 0x59][..],
            Some(InputEncoding::Windows1252),
        ),
        (&[0x08, 0x17, 0x66][..], pages(P::Cp865)),
        (&[0x1C, 0x6C][..], pages(P::Cp863)),
        (&[0x1F, 0x22, 0x23, 0x40, 0x64, 0x87][..], pages(P::Cp852)),
        (&[0x24][..], pages(P::Cp860)),
        (&[0x26, 0x65][..], pages(P::Cp866)),
        (&[0x50, 0x7C][..], pages(P::Windows874)),
        (&[0x67][..], pages(P::Cp861)),
        (&[0x6A, 0x86][..], pages(P::Cp737)),
        (&[0x6B, 0x88][..], pages(P::Cp857)),
        (&[0x7D][..], pages(P::Windows1255)),
        (&[0x7E][..], pages(P::Windows1256)),
        (&[0xC8][..], pages(P::Windows1250)),
        (&[0xC9][..], pages(P::Windows1251)),
        (&[0xCA][..], pages(P::Windows1254)),
        (&[0xCB][..], pages(P::Windows1253)),
        (&[0xCC][..], pages(P::Windows1257)),
    ]
    .into_iter()
    .flat_map(|(bytes, encoding)| bytes.iter().map(move |&byte| (byte, encoding)))
    .collect();
    let dir = tempfile::tempdir().unwrap();
    let high: Vec<u8> = (0x80..=0xFFu8).collect();
    let outcome = |driver: u8, encoding: Option<InputEncoding>| {
        let path = write(dir.path(), "all.dbf", &one_text_row_of(driver, &high));
        let csv = CsvOptions {
            encoding,
            ..Default::default()
        };
        to_csv(&path, &csv).map_err(|error| error.to_string())
    };
    for (driver, encoding) in mapped {
        assert_eq!(
            outcome(driver, None),
            outcome(0x00, encoding),
            "driver {driver:#04x}"
        );
    }
}

fn one_text_row_of(driver: u8, bytes: &[u8]) -> Vec<u8> {
    let fields = [field("TXT", b'C', 128, 0)];
    table(0x03, driver, &fields, &[record(0x20, &[pad(bytes, 128)])])
}
