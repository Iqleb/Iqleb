use super::support::*;
use iqleb_core::OnExisting;

#[test]
fn converts_arabic_rtl_and_emoji_names() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("بيانات 📊");
    std::fs::create_dir(&dir).unwrap();
    let input = dir.join("تقرير\u{200F}-٢٠٢٦ 😀.csv");
    std::fs::write(&input, CSV).unwrap();
    let output = dir.join("تقرير\u{200F}-٢٠٢٦ 😀.jsonl");

    to_jsonl(&input, &output, OnExisting::Preserve).unwrap();

    assert_eq!(std::fs::read_to_string(&output).unwrap(), JSONL);
    assert_eq!(
        entries(&dir),
        ["تقرير\u{200F}-٢٠٢٦ 😀.csv", "تقرير\u{200F}-٢٠٢٦ 😀.jsonl"]
    );

    let error = to_jsonl(&input, &output, OnExisting::Preserve).unwrap_err();
    assert!(error.is_destination_occupied(), "{error}");
    assert!(
        error.to_string().contains("تقرير\u{200F}-٢٠٢٦ 😀.jsonl"),
        "{error}"
    );
}

#[test]
fn refuses_an_output_that_is_an_arabic_named_input() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("ملف 🗂.csv");
    std::fs::write(&input, CSV).unwrap();

    let error = to_jsonl(&input, &input, OnExisting::Replace).unwrap_err();

    assert_eq!(error.kind(), "output-is-input", "{error}");
    assert!(error.to_string().contains("ملف 🗂.csv"), "{error}");
    assert_eq!(std::fs::read_to_string(&input).unwrap(), CSV);
}

#[cfg(windows)]
#[test]
fn converts_an_emoji_name_near_the_utf16_name_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let stem = "😀".repeat(124);
    let input = tmp.path().join(format!("{stem}.csv"));
    std::fs::write(&input, CSV).unwrap();
    let output = tmp.path().join(format!("{stem}.jsonl"));
    assert_eq!(
        output
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .encode_utf16()
            .count(),
        254
    );

    to_jsonl(&input, &output, OnExisting::Preserve).unwrap();

    assert_eq!(std::fs::read_to_string(&output).unwrap(), JSONL);
    assert_eq!(
        entries(tmp.path()),
        [format!("{stem}.csv"), format!("{stem}.jsonl")]
    );
}
