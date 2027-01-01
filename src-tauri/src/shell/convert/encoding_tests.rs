use super::*;
use crate::inputs::plan_file_outputs;

const WINDOWS_1252: &[u8] =
    include_bytes!("../../../../core/tests/fixtures/code-pages/windows-1252.csv");
const WINDOWS_1256: &[u8] =
    include_bytes!("../../../../core/tests/fixtures/code-pages/windows-1256.csv");
const WINDOWS_1251: &[u8] =
    include_bytes!("../../../../core/tests/fixtures/code-pages/windows-1251.csv");

fn convert_bytes(name: &str, contents: &[u8]) -> (Result<Vec<String>, String>, String) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    std::fs::write(&input, contents).unwrap();
    let planned = plan_file_outputs(vec![input.clone()], OutputFormat::Json).unwrap();
    let outcome = convert_one(&input, &planned[0].1, OutputFormat::Json);
    let written = planned[0]
        .1
        .as_ref()
        .ok()
        .and_then(|output| std::fs::read_to_string(output.path()).ok())
        .unwrap_or_default();
    (outcome.result.map(|converted| converted.notes), written)
}

fn advice(name: &str, encoding: &str) -> String {
    format!(
        "{name} was read as {encoding}, the code page its bytes show, because it is not UTF-8. \
         If its text looks wrong, open it in Iqleb and pick its encoding under Text encoding \
         in Inspect."
    )
}

#[test]
fn an_unmarked_windows_1252_file_converts_and_names_its_code_page() {
    let (notes, written) = convert_bytes("latin.csv", WINDOWS_1252);
    assert_eq!(notes, Ok(vec![advice("latin.csv", "Windows-1252")]));
    assert!(written.contains("Jos\u{e9} M\u{fc}ller"), "{written}");
}

#[test]
fn an_unmarked_windows_1256_file_converts_and_names_its_code_page() {
    let (notes, written) = convert_bytes("arabic.csv", WINDOWS_1256);
    assert_eq!(notes, Ok(vec![advice("arabic.csv", "Windows-1256")]));
    assert!(
        written.contains("\u{627}\u{644}\u{627}\u{633}\u{645}"),
        "{written}"
    );
    assert!(!written.contains('\u{fffd}'), "{written}");
}

#[test]
fn a_utf8_file_with_accents_carries_no_encoding_advice() {
    let (notes, written) =
        convert_bytes("utf8.csv", "name,city\nJos\u{e9},Z\u{fc}rich\n".as_bytes());
    assert_eq!(notes, Ok(Vec::new()));
    assert!(written.contains("Jos\u{e9}"), "{written}");
}

#[test]
fn a_semicolon_windows_1252_file_names_its_code_page_before_its_delimiter() {
    let (notes, _) = convert_bytes(
        "prix.csv",
        b"nom;ville\nJos\xE9;Z\xFCrich\nFran\xE7oise;Besan\xE7on\n",
    );
    let notes = notes.unwrap();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert_eq!(notes[0], advice("prix.csv", "Windows-1252"));
    assert!(
        notes[1].starts_with("prix.csv was read with ';' as its delimiter"),
        "{notes:?}"
    );
}

#[test]
fn a_code_page_iqleb_cannot_tell_keeps_its_refusal_without_encoding_advice() {
    let (notes, written) = convert_bytes("cyrillic.csv", WINDOWS_1251);
    let error = notes.unwrap_err();
    assert!(!error.contains("was read as"), "{error}");
    assert!(written.is_empty());
}
