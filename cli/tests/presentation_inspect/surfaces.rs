use super::support::deck_file;
use crate::common::{formats_json, run_on, stderr_of, stdout_of};

#[test]
fn human_inspection_summarises_the_deck_and_says_it_is_beta() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = deck_file(directory.path(), "powerpoint-shaped.pptx");
    let output = run_on(&["inspect"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let stdout = stdout_of(&output);
    for needle in [
        "format:  PowerPoint presentation",
        "mode:    beta PPTX inspection (read-only; nothing is rendered)",
        "slides:  4",
        "size:    960 × 540 pt (12192000 × 6858000 EMU)",
        "hidden:  4",
        "notes:   4",
        "masters: 1, layouts: 2, themes: 1",
        "objects: 9 shapes, 1 pictures, 1 tables, 1 groups",
        "fonts:   Calibri, Calibri Light",
        "unsupported: chart × 1 (slides 3)",
        "unsupported: smartart × 1 (slides 3)",
        "unsupported: animation × 1 (slides 3)",
        "unsupported: transition × 1 (slides 3)",
    ] {
        assert!(stdout.contains(needle), "missing {needle:?} in:\n{stdout}");
    }
    assert!(
        stderr_of(&output).contains("Beta, read-only PPTX inspection"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn a_deck_lists_png_jpg_and_pdf_as_beta_targets() {
    let value = formats_json();
    assert_eq!(
        value["familyAvailability"]["presentation"]["available"],
        serde_json::json!(true),
        "{value}"
    );
    let pptx = value["formats"]
        .as_array()
        .and_then(|formats| formats.iter().find(|format| format["format"] == "pptx"))
        .expect("pptx is listed");
    assert_eq!(
        pptx["allowedOutputs"],
        serde_json::json!(["png", "jpg", "pdf"]),
        "{pptx}"
    );
    assert_eq!(
        pptx["maturity"],
        serde_json::json!(["beta", "beta", "beta"]),
        "{pptx}"
    );
}

#[test]
fn hostile_decks_refuse_with_a_named_code() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = directory.path().join("locked.pptx");
    let mut bytes = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    bytes.resize(1024, 0);
    std::fs::write(&input, bytes).expect("write encrypted stand-in");
    let output = run_on(&["inspect", "--json"], &input);
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("encrypted"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn a_complete_preview_has_no_truncation_mark() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = deck_file(directory.path(), "keynote-shaped.pptx");
    let output = run_on(&["inspect"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        stdout
            .lines()
            .any(|line| line == "preview:  Designed in Keynote"),
        "{stdout}"
    );
}
