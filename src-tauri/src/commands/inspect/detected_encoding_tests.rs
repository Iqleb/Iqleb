use serde_json::{json, Value};

use super::*;

const WINDOWS_1252: &[u8] =
    include_bytes!("../../../../core/tests/fixtures/code-pages/windows-1252.csv");
const WINDOWS_1256: &[u8] =
    include_bytes!("../../../../core/tests/fixtures/code-pages/windows-1256.csv");
const WINDOWS_1251: &[u8] =
    include_bytes!("../../../../core/tests/fixtures/code-pages/windows-1251.csv");
const HUNGARIAN: &[u8] = b"id,n\xE9v,v\xE1ros\n1,Kov\xE1cs Ildik\xF3,Gy\xF5r\n2,Sz\xFBcs Ern\xF5,H\xF3dmez\xF5v\xE1s\xE1rhely\n";
const CZECH: &[u8] = b"id,jm\xE9no,m\xECsto\n1,Ji\xF8\xED Dvo\xF8\xE1k,Plze\xF2\n2,R\xF9\x9Eena Nov\xE1kov\xE1,\xC8esk\xE9 Bud\xECjovice\n";

pub(super) fn opened(name: &str, contents: &[u8], dialect: Value) -> Result<Value, IqlebError> {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(name);
    std::fs::write(&path, contents).expect("write input");
    let csv = serde_json::from_value::<DialectArgs>(dialect)
        .expect("dialect")
        .into_options()
        .expect("options");
    open_inspection(&path, None, &csv)
        .map(|inspection| serde_json::to_value(inspection).expect("json"))
}

#[test]
fn the_desktop_dialect_reads_an_unmarked_windows_1252_file_as_detected() {
    let value = opened("latin.csv", WINDOWS_1252, json!({})).expect("inspect");

    assert_eq!(value["sample"][0][1], "Jos\u{e9} M\u{fc}ller");
    assert_eq!(value["textReading"]["encoding"], "Windows-1252");
    assert_eq!(value["textReading"]["encodingSource"], "detected");
}

#[test]
fn the_desktop_dialect_reads_an_unmarked_windows_1256_file_as_detected() {
    let value = opened("arabic.csv", WINDOWS_1256, json!({})).expect("inspect");

    assert_eq!(
        value["columns"][1]["name"],
        "\u{627}\u{644}\u{627}\u{633}\u{645}"
    );
    assert_eq!(value["textReading"]["encoding"], "Windows-1256");
    assert_eq!(value["textReading"]["encodingSource"], "detected");
}

#[test]
fn the_desktop_dialect_keeps_a_utf8_file_with_accents_as_utf8() {
    let value = opened(
        "utf8.csv",
        "name,city\nJos\u{e9},Z\u{fc}rich\n".as_bytes(),
        json!({}),
    )
    .expect("inspect");

    assert_eq!(value["sample"][0][0], "Jos\u{e9}");
    assert_eq!(value["textReading"]["encoding"], "UTF-8");
    assert_eq!(value["textReading"]["encodingSource"], "default");
}

#[test]
fn an_encoding_picked_over_a_detected_one_is_named_as_chosen() {
    let value = opened(
        "arabic.csv",
        WINDOWS_1256,
        json!({ "encoding": "windows-1252" }),
    )
    .expect("inspect");

    assert_eq!(value["textReading"]["encoding"], "Windows-1252");
    assert_eq!(value["textReading"]["encodingSource"], "chosen");
}

#[test]
fn a_caption_file_in_a_detected_code_page_names_it_without_a_delimiter() {
    let value = opened(
        "film.srt",
        include_bytes!(
            "../../../../core/tests/fixtures/captions/encodings/arabic-windows-1256.srt"
        ),
        json!({}),
    )
    .expect("inspect");

    assert_eq!(
        value["textReading"],
        json!({
            "delimiter": null,
            "delimiterSource": "chosen",
            "encoding": "Windows-1256",
            "encodingSource": "detected",
        })
    );
}

#[test]
fn an_encoding_picked_for_a_detected_caption_file_is_named_as_chosen() {
    let value = opened(
        "film.srt",
        include_bytes!(
            "../../../../core/tests/fixtures/captions/encodings/arabic-windows-1256.srt"
        ),
        json!({ "encoding": "windows-1252" }),
    )
    .expect("inspect");

    assert_eq!(value["textReading"]["encoding"], "Windows-1252");
    assert_eq!(value["textReading"]["encodingSource"], "chosen");
}

#[test]
fn an_encoding_picked_for_a_utf8_caption_file_has_no_text_reading() {
    let value = opened(
        "film.srt",
        b"1\n00:00:01,000 --> 00:00:02,000\nJose\n",
        json!({ "encoding": "windows-1252" }),
    )
    .expect("inspect");

    assert_eq!(value["textReading"], Value::Null);
}

#[test]
fn a_utf8_caption_file_has_no_text_reading() {
    let value = opened(
        "film.srt",
        "1\n00:00:01,000 --> 00:00:02,000\nJos\u{e9}\n".as_bytes(),
        json!({}),
    )
    .expect("inspect");

    assert_eq!(value["textReading"], Value::Null);
}

#[test]
fn a_code_page_iqleb_cannot_tell_keeps_the_guided_refusal() {
    let error = opened("cyrillic.csv", WINDOWS_1251, json!({})).unwrap_err();

    assert_eq!(
        AppError::from(error)
            .fields
            .get("detailTag")
            .map(String::as_str),
        Some("not-utf8-delimited")
    );
}

#[test]
fn a_central_european_file_offers_both_readings_and_reads_correctly_with_the_second() {
    for (contents, misread, correct, cell) in [
        (
            HUNGARIAN,
            "1,Kov\u{e1}cs Ildik\u{f3},Gy\u{f5}r",
            "1,Kov\u{e1}cs Ildik\u{f3},Gy\u{151}r",
            "Gy\u{151}r",
        ),
        (
            CZECH,
            "id,jm\u{e9}no,m\u{ec}sto",
            "id,jm\u{e9}no,m\u{11b}sto",
            "Plze\u{148}",
        ),
    ] {
        let value = opened("export.csv", contents, json!({})).expect("inspect");
        assert_eq!(
            value["textReading"]["encodingChoices"],
            json!([
                { "value": "windows-1252", "name": "Windows-1252", "line": misread },
                { "value": "windows-1250", "name": "Windows-1250", "line": correct },
            ])
        );

        let picked = value["textReading"]["encodingChoices"][1]["value"].clone();
        let chosen =
            opened("export.csv", contents, json!({ "encoding": picked })).expect("inspect");
        assert_eq!(chosen["sample"][0][2], cell);
        assert_eq!(chosen["textReading"]["encodingSource"], "chosen");
        assert_eq!(chosen["textReading"].get("encodingChoices"), None);
    }
}
