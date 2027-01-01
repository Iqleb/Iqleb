use iqleb_core::{CodePage, CsvOptions, InputEncoding, NoteDetail, NoteKind, OutputFormat};

use super::*;

const WINDOWS_1252: &[u8] =
    include_bytes!("../../../../core/tests/fixtures/code-pages/windows-1252.csv");
const WINDOWS_1256: &[u8] =
    include_bytes!("../../../../core/tests/fixtures/code-pages/windows-1256.csv");
const WINDOWS_1251: &[u8] =
    include_bytes!("../../../../core/tests/fixtures/code-pages/windows-1251.csv");
const SEMICOLON_ADVICE: &str = "This file was read with ';' as its delimiter, because ';' recurs in its first lines where ',', the default for its extension, does not. To split it on ',' instead, set ',' as the delimiter in Text options.";

fn desktop_csv() -> CsvOptions {
    crate::commands::options::DialectArgs::default()
        .into_options()
        .expect("default dialect")
}

fn row(name: &str, contents: &[u8], csv: CsvOptions) -> (BatchFileOutcome, String) {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join(name);
    std::fs::write(&input, contents).expect("write input");
    let output = dir.path().join("out.json");
    let options = ConvertOptions {
        to: OutputFormat::Json,
        csv,
        ..ConvertOptions::default()
    };
    let outcome = batch_outcome(0, name.to_owned(), &input, &output, &options);
    let written = std::fs::read_to_string(&output).unwrap_or_default();
    (outcome, written)
}

fn detail(encoding: &str) -> NoteDetail {
    NoteDetail {
        key: Some(encoding.into()),
        ..NoteDetail::new(NoteKind::DetectedEncoding)
    }
}

fn advice(encoding: &str) -> String {
    format!(
        "This file was read as {encoding}, the code page its bytes show, because it is not \
         UTF-8. If its text looks wrong, pick its encoding under Text encoding in Text options."
    )
}

#[test]
fn an_unmarked_windows_1252_row_converts_and_names_its_code_page() {
    let (outcome, written) = row("latin.csv", WINDOWS_1252, desktop_csv());
    assert!(outcome.ok, "{:?}", outcome.error);
    assert_eq!(outcome.notes, [advice("Windows-1252")]);
    assert_eq!(outcome.note_details, [detail("Windows-1252")]);
    assert!(written.contains("Jos\u{e9} M\u{fc}ller"), "{written}");
    assert!(!written.contains('\u{fffd}'), "{written}");
}

#[test]
fn an_unmarked_windows_1256_row_converts_and_names_its_code_page() {
    let (outcome, written) = row("arabic.csv", WINDOWS_1256, desktop_csv());
    assert!(outcome.ok, "{:?}", outcome.error);
    assert_eq!(outcome.notes, [advice("Windows-1256")]);
    assert_eq!(outcome.note_details, [detail("Windows-1256")]);
    assert!(
        written.contains("\u{627}\u{644}\u{627}\u{633}\u{645}"),
        "{written}"
    );
    assert!(!written.contains('\u{fffd}'), "{written}");
}

#[test]
fn a_utf8_row_with_accents_stays_utf8_and_carries_no_encoding_note() {
    let (outcome, written) = row(
        "utf8.csv",
        "name,city\nJos\u{e9},Z\u{fc}rich\n".as_bytes(),
        desktop_csv(),
    );
    assert!(outcome.ok, "{:?}", outcome.error);
    assert!(outcome.notes.is_empty(), "{:?}", outcome.notes);
    assert!(written.contains("Jos\u{e9}"), "{written}");
}

#[test]
fn an_encoding_picked_in_text_options_carries_no_encoding_note() {
    let csv = CsvOptions {
        encoding: Some(InputEncoding::CodePage(CodePage::Windows1256)),
        ..desktop_csv()
    };
    let (outcome, _) = row("arabic.csv", WINDOWS_1256, csv);
    assert!(outcome.ok, "{:?}", outcome.error);
    assert!(outcome.notes.is_empty(), "{:?}", outcome.notes);
}

#[test]
fn a_semicolon_windows_1252_row_names_its_code_page_then_its_delimiter() {
    let (outcome, _) = row(
        "prix.csv",
        b"nom;ville\nJos\xE9;Z\xFCrich\nFran\xE7oise;Besan\xE7on\n",
        desktop_csv(),
    );
    assert!(outcome.ok, "{:?}", outcome.error);
    assert_eq!(
        outcome.notes,
        [advice("Windows-1252"), SEMICOLON_ADVICE.to_owned()]
    );
    assert_eq!(
        outcome.note_details,
        [
            detail("Windows-1252"),
            NoteDetail {
                key: Some(";".into()),
                ..NoteDetail::new(NoteKind::SuggestedDelimiter)
            }
        ]
    );
}

#[test]
fn a_code_page_iqleb_cannot_tell_is_refused_without_an_encoding_note() {
    let (outcome, written) = row("cyrillic.csv", WINDOWS_1251, desktop_csv());
    assert!(!outcome.ok);
    assert!(outcome.notes.is_empty(), "{:?}", outcome.notes);
    assert!(written.is_empty());
}
