use crate::common::{run_between, stderr_of, stdout_of, write_file};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};
use std::process::Output;

const LANDSCAPE: &[u8] = b"/MediaBox [0 0 841.8898 595.2756]";
const PORTRAIT: &[u8] = b"/MediaBox [0 0 595.2756 841.8898]";

fn workbook(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut book = Workbook::new();
    for (name, rows) in [("people", 3u32), ("notes", 2)] {
        let sheet = book.add_worksheet().set_name(name).unwrap();
        sheet.write_string(0, 0, "id").unwrap();
        for row in 1..=rows {
            sheet.write_number(row, 0, f64::from(row)).unwrap();
        }
    }
    book.save(&path).unwrap();
    path
}

fn convert(args: &[&str], input: &Path) -> Output {
    run_between(&["convert"], input, args)
}

fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

fn pages(path: &Path) -> usize {
    let bytes = std::fs::read(path).unwrap();
    let needle = b"/Type /Page /Parent";
    bytes.windows(needle.len()).filter(|w| *w == needle).count()
}

#[test]
fn orientation_overrides_the_automatic_page_shape() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.csv", "a,b\n1,2\n");
    for (flag, media, rejected) in [
        ("landscape", LANDSCAPE, PORTRAIT),
        ("portrait", PORTRAIT, LANDSCAPE),
        ("auto", PORTRAIT, LANDSCAPE),
    ] {
        let output = dir.path().join(format!("{flag}.pdf"));
        let result = convert(
            &["--orientation", flag, "-o", output.to_str().unwrap()],
            &input,
        );
        assert!(result.status.success(), "{}", stderr_of(&result));
        let bytes = std::fs::read(&output).unwrap();
        assert!(contains(&bytes, media), "{flag}");
        assert!(!contains(&bytes, rejected), "{flag}");
    }
}

#[test]
fn the_header_repetition_flag_changes_the_page_count_of_a_tall_table() {
    let dir = tempfile::tempdir().unwrap();
    let text: String = std::iter::once("n\n".to_string())
        .chain((0..530).map(|row| format!("{row}\n")))
        .collect();
    let input = write_file(dir.path(), "tall.csv", text);
    let repeated = dir.path().join("repeated.pdf");
    let once = dir.path().join("once.pdf");
    assert!(convert(&["-o", repeated.to_str().unwrap()], &input)
        .status
        .success());
    assert!(convert(
        &["--no-repeat-header", "-o", once.to_str().unwrap()],
        &input
    )
    .status
    .success());
    assert!(pages(&once) < pages(&repeated));
}

#[test]
fn the_table_flags_are_refused_off_pdf_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.csv", "a\n1\n");
    for args in [
        &["--to", "json", "--orientation", "landscape"][..],
        &["--to", "json", "--no-repeat-header"],
        &["--to", "json", "--sheet", "all", "--split-sheets"],
    ] {
        let result = convert(args, &input);
        assert_eq!(result.status.code(), Some(1), "{args:?}");
        assert!(
            stderr_of(&result).contains(
                "--orientation, --no-repeat-header and --split-sheets only apply to PDF output; pass --to pdf, or -o with a .pdf name."
            ),
            "{}",
            stderr_of(&result)
        );
    }
    assert!(!dir.path().join("t.json").exists());
}

#[test]
fn an_unknown_orientation_is_a_usage_error_naming_the_choices() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.csv", "a\n1\n");
    let result = convert(&["--orientation", "sideways", "--to", "pdf"], &input);
    assert_eq!(result.status.code(), Some(2));
    let message = stderr_of(&result);
    assert!(
        message.contains("auto") && message.contains("portrait") && message.contains("landscape"),
        "{message}"
    );
    assert!(!dir.path().join("t.pdf").exists());
}

#[test]
fn an_unknown_page_size_and_an_oversized_margin_are_usage_errors() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.csv", "a\n1\n");
    for args in [&["--page-size", "b5"][..], &["--margin", "51"]] {
        let result = convert(&[&["--to", "pdf"][..], args].concat(), &input);
        assert_eq!(result.status.code(), Some(2), "{args:?}");
    }
    assert!(!dir.path().join("t.pdf").exists());
}

#[test]
fn split_sheets_needs_every_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path());
    let result = convert(&["--to", "pdf", "--split-sheets"], &book);
    assert_eq!(result.status.code(), Some(1));
    assert!(
        stderr_of(&result).contains("--split-sheets only applies with --sheet all."),
        "{}",
        stderr_of(&result)
    );
    assert!(!dir.path().join("book.pdf").exists());
}

#[test]
fn every_sheet_prints_into_one_pdf_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path());
    let result = convert(&["--to", "pdf", "--sheet", "all"], &book);
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert_eq!(pages(&dir.path().join("book.pdf")), 2);
    assert!(!dir.path().join("book-people.pdf").exists());
    assert!(!dir.path().join("book-notes.pdf").exists());
}

#[test]
fn split_sheets_writes_one_pdf_per_sheet_with_the_page_options() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path());
    let result = convert(
        &[
            "--to",
            "pdf",
            "--sheet",
            "all",
            "--split-sheets",
            "--orientation",
            "landscape",
        ],
        &book,
    );
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert!(
        stdout_of(&result).contains("2 sheets converted"),
        "{}",
        stdout_of(&result)
    );
    for name in ["book-people.pdf", "book-notes.pdf"] {
        let bytes = std::fs::read(dir.path().join(name)).unwrap();
        assert!(contains(&bytes, LANDSCAPE), "{name}");
    }
    assert!(!dir.path().join("book.pdf").exists());
}

#[test]
fn split_sheets_keeps_an_existing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path());
    let victim = write_file(dir.path(), "book-people.pdf", "kept");
    let result = convert(
        &[
            "--to",
            "pdf",
            "--sheet",
            "all",
            "--split-sheets",
            "--skip-existing",
        ],
        &book,
    );
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert_eq!(std::fs::read(&victim).unwrap(), b"kept");
    assert!(dir.path().join("book-notes.pdf").is_file());
}
