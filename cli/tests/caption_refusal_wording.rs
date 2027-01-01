use std::path::{Path, PathBuf};

use crate::common::{core_fixture, run_on, run_on_two, stderr_of, write_file};

const RIGHT_TO_LEFT: [&str; 2] = ["arabic-iso-8859-6.srt", "hebrew-windows-1255.srt"];
const ARABIC_WITHOUT_ARTICLE: &[u8] =
    b"1\n00:00:01,000 --> 00:00:02,000\n\xE3\xD1\xCD\xC8\xC7 \xDF\xED\xDD\n";
const WESTERN_SYMBOL_ONLY: &[u8] = b"1\n00:00:01,000 --> 00:00:02,000\nPrice \xA35\n";

fn encoded(name: &str) -> PathBuf {
    core_fixture("captions/encodings").join(name)
}

fn convert_json(input: &Path, directory: &Path) -> serde_json::Value {
    let name = input.display();
    let output = run_on_two(
        &["convert", "--json", "-o"],
        directory.join("out.vtt"),
        input,
    );
    assert!(!output.status.success(), "{name}");
    let summary: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    summary["results"][0].clone()
}

fn inspect_message(input: &Path) -> String {
    let name = input.display();
    let output = run_on(&["inspect"], input);
    assert!(!output.status.success(), "{name}");
    stderr_of(&output)
}

fn offers_every_arabic_and_hebrew_page(message: &str, name: &str) {
    for page in [
        "windows-1256",
        "windows-1255",
        "iso-8859-6",
        "windows-1251",
        "windows-1253",
    ] {
        assert!(message.contains(page), "{name}: {message}");
    }
    assert!(message.contains("does not guess"), "{name}: {message}");
}

#[test]
fn non_latin_bytes_are_offered_every_page_in_convert_and_inspect() {
    let dir = tempfile::tempdir().unwrap();
    for name in RIGHT_TO_LEFT {
        let result = convert_json(&encoded(name), dir.path());
        let message = result["error"].as_str().unwrap();
        offers_every_arabic_and_hebrew_page(message, name);
        assert_eq!(result["errorFields"]["detailTag"], "not-utf8-delimited");
        assert_eq!(result["errorFields"]["legacy"], "non-latin", "{name}");
        offers_every_arabic_and_hebrew_page(&inspect_message(&encoded(name)), name);
    }
    let input = write_file(dir.path(), "arabic.srt", ARABIC_WITHOUT_ARTICLE);
    let result = convert_json(&input, dir.path());
    offers_every_arabic_and_hebrew_page(result["error"].as_str().unwrap(), "arabic.srt");
    assert_eq!(result["errorFields"]["legacy"], "non-latin");
    offers_every_arabic_and_hebrew_page(&inspect_message(&input), "arabic.srt");
}

#[test]
fn russian_and_greek_bytes_are_offered_their_pages_in_convert_and_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let head: &[u8] = b"1\n00:00:01,000 --> 00:00:02,000\n";
    for (file, text) in [
        (
            "russian-1251.srt",
            &b"\xCF\xF0\xE8\xE2\xE5\xF2, \xEC\xE8\xF0!\n"[..],
        ),
        (
            "greek-1253.srt",
            &b"\xC3\xE5\xE9\xDC \xF3\xEF\xF5 \xEA\xFC\xF3\xEC\xE5\n"[..],
        ),
    ] {
        let input = write_file(dir.path(), file, [head, text].concat());
        let result = convert_json(&input, dir.path());
        assert_eq!(result["errorFields"]["legacy"], "non-latin", "{file}");
        for message in [
            result["error"].as_str().unwrap().to_string(),
            inspect_message(&input),
        ] {
            offers_every_arabic_and_hebrew_page(&message, file);
            assert!(message.contains("Cyrillic"), "{file}: {message}");
        }
    }
}

#[test]
fn gbk_bytes_are_told_to_re_save_as_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let name = "chinese-gbk.srt";
    let result = convert_json(&encoded(name), dir.path());
    let message = result["error"].as_str().unwrap();
    assert_eq!(result["errorFields"]["legacy"], "double-byte");
    for text in [message.to_string(), inspect_message(&encoded(name))] {
        assert!(text.contains("re-save the file as UTF-8"), "{text}");
        assert!(!text.contains("if its text is Western European"), "{text}");
        assert!(!text.contains("windows-1256"), "{text}");
    }
}

#[test]
fn western_bytes_keep_the_windows_1252_advice() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "western.srt", WESTERN_SYMBOL_ONLY);
    let result = convert_json(&input, dir.path());
    let message = result["error"].as_str().unwrap();
    assert!(
        message.contains("set the input encoding to windows-1252")
            && message.contains("--input-encoding on the command line"),
        "{message}"
    );
    assert!(!message.contains("windows-1256"), "{message}");
    assert!(result["errorFields"].get("legacy").is_none());
}
