use crate::common::{run_between, stderr_of, write_file};
use crate::image_to_pdf::picture;
use crate::images_support::tiff_fixtures;
use rust_xlsxwriter::Workbook;
use std::path::Path;
use std::process::Output;

fn inspect(input: &Path, args: &[&str]) -> Output {
    run_between(&["inspect"], input, args)
}

fn refusal(input: &Path, selector: &[&str]) -> String {
    let output = inspect(input, selector);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    stderr_of(&output)
}

#[test]
fn inputs_without_selectable_parts_get_the_selector_refusal() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "a.csv",
        "a.tsv",
        "a.psv",
        "a.txt",
        "a.json",
        "a.jsonl",
        "a.parquet",
        "a.arrow",
        "a.avro",
        "a.orc",
        "a.pdf",
        "a.docx",
        "a.md",
    ] {
        let input = write_file(dir.path(), name, "x");
        let message = refusal(&input, &["--sheet", "all"]);
        assert!(!message.contains("--list-sheets"), "{name}: {message}");
        assert!(
            message.contains("selector") && message.contains(name),
            "{name}: {message}"
        );
    }
}

#[test]
fn images_are_told_to_pass_a_frame_number_that_works() {
    let dir = tempfile::tempdir().unwrap();
    let single = picture(dir.path(), "one.png", 8, 8);
    let multi = write_file(dir.path(), "two.tif", tiff_fixtures::multipage_tiff());
    for input in [single, multi] {
        let message = refusal(&input, &["--sheet", "all"]);
        assert!(!message.contains("--list-sheets"), "{message}");
        assert!(message.contains("--sheet 0"), "{message}");
        let followed = inspect(&input, &["--sheet", "0"]);
        assert!(followed.status.success(), "{}", stderr_of(&followed));
    }
}

#[test]
fn workbooks_and_databases_keep_the_list_sheets_advice() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xlsx");
    let mut workbook = Workbook::new();
    workbook.add_worksheet();
    workbook.save(&book).unwrap();
    let database = dir.path().join("app.db");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("CREATE TABLE t (id INTEGER);")
        .unwrap();
    for input in [book, database] {
        let message = refusal(&input, &["--sheet", "all"]);
        assert!(
            message.starts_with("inspect reports one sheet or table at a time; run 'iqleb inspect <file> --list-sheets'"),
            "{message}"
        );
        let followed = inspect(&input, &["--list-sheets"]);
        assert!(followed.status.success(), "{}", stderr_of(&followed));
    }
}
