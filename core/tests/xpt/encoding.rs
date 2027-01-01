use iqleb_core::{convert, ConvertOptions, CsvOptions, InputEncoding, IqlebError, OutputFormat};

use super::support::{character, numeric, refusal, single, text, write, Variable};

fn convert_as(bytes: &[u8], encoding: Option<InputEncoding>) -> Result<String, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "coded.xpt", bytes);
    let output = dir.path().join("coded.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        csv: CsvOptions {
            encoding,
            ..Default::default()
        },
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).unwrap())
}

fn latin_values() -> Vec<u8> {
    single(
        vec![character("name", 4)],
        vec![vec![vec![b'c', b'a', b'f', 0xe9]], vec![text("ok", 4)]],
    )
}

#[test]
fn a_declared_windows_1252_reads_text_beyond_ascii() {
    let csv = convert_as(&latin_values(), Some(InputEncoding::Windows1252)).unwrap();
    assert_eq!(csv, "name\ncafé\nok\n");
}

#[test]
fn a_declared_code_page_decides_the_characters() {
    let bytes = single(vec![character("name", 2)], vec![vec![vec![0xe1, 0xe2]]]);
    let cyrillic = InputEncoding::parse("windows-1251").unwrap();
    assert_eq!(convert_as(&bytes, Some(cyrillic)).unwrap(), "name\nбв\n");
    let greek = InputEncoding::parse("windows-1253").unwrap();
    assert_eq!(convert_as(&bytes, Some(greek)).unwrap(), "name\nαβ\n");
}

#[test]
fn a_declared_utf_8_reads_names_labels_and_values() {
    let variable = Variable {
        label: "prénom",
        ..character("café", 8)
    };
    let bytes = single(vec![variable], vec![vec![text("zoë", 8)]]);
    assert_eq!(
        convert_as(&bytes, Some(InputEncoding::Utf8)).unwrap(),
        "café\nzoë\n"
    );
}

#[test]
fn a_byte_the_declared_encoding_does_not_define_is_refused_by_column_and_row() {
    let bytes = single(
        vec![character("name", 1)],
        vec![vec![text("a", 1)], vec![vec![0x81]]],
    );
    let message = convert_as(&bytes, Some(InputEncoding::Windows1252))
        .unwrap_err()
        .to_string();
    assert!(message.contains("column 'name'"), "{message}");
    assert!(message.contains("row 2"), "{message}");
    assert!(message.contains("0x81"), "{message}");
}

#[test]
fn utf_8_that_is_not_valid_is_refused_when_declared() {
    let message = convert_as(&latin_values(), Some(InputEncoding::Utf8))
        .unwrap_err()
        .to_string();
    assert!(message.contains("0xE9"), "{message}");
}

#[test]
fn utf_16_is_refused_for_a_transport_file() {
    for encoding in [InputEncoding::Utf16Le, InputEncoding::Utf16Be] {
        let message = convert_as(&latin_values(), Some(encoding))
            .unwrap_err()
            .to_string();
        assert!(message.contains("never uses"), "{message}");
    }
}

#[test]
fn without_a_declaration_text_beyond_ascii_is_refused_and_names_the_option() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "latin.xpt", &latin_values());
    let message = refusal(&input);
    assert!(message.contains("column 'name'"), "{message}");
    assert!(message.contains("row 1"), "{message}");
    assert!(message.contains("--input-encoding"), "{message}");
}

#[test]
fn a_declared_encoding_leaves_ascii_files_unchanged() {
    let bytes = single(
        vec![character("name", 4), numeric("n", 8)],
        vec![vec![
            text("abc", 4),
            0x4110_0000_0000_0000u64.to_be_bytes().to_vec(),
        ]],
    );
    let plain = convert_as(&bytes, None).unwrap();
    for encoding in [InputEncoding::Utf8, InputEncoding::Windows1252] {
        assert_eq!(convert_as(&bytes, Some(encoding)).unwrap(), plain);
    }
}

#[test]
fn a_member_name_beyond_ascii_is_still_refused_by_name() {
    let mut bytes = single(vec![character("name", 1)], vec![]);
    let at = bytes
        .windows(8)
        .position(|window| window == b"DATA    ")
        .unwrap();
    bytes[at] = 0xe9;
    let message = convert_as(&bytes, Some(InputEncoding::Windows1252))
        .unwrap_err()
        .to_string();
    assert!(message.contains("member name is not ASCII"), "{message}");
}

#[test]
fn without_a_declaration_utf_8_beyond_ascii_is_refused_too() {
    let bytes = single(vec![character("name", 4)], vec![vec![text("é", 4)]]);
    let message = convert_as(&bytes, None).unwrap_err().to_string();
    assert!(message.contains("not ASCII"), "{message}");
}
