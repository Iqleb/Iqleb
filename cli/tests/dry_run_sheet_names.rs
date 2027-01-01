use crate::common::{core_fixture, iqleb, stderr_of, stdout_of, write_file};
use crate::docx::write_stored_zip;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Output;

fn run(dir: &Path, input: &Path, selector: &[&str], extra: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .arg("convert")
        .arg(input)
        .args(selector)
        .args(["-o", "out.json"])
        .args(extra)
        .output()
        .unwrap()
}

fn xlsx(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut book = rust_xlsxwriter::Workbook::new();
    for name in ["Sheet1", "My Sheet", "ünï", "it's"] {
        let sheet = book.add_worksheet().set_name(name).unwrap();
        sheet.write_string(0, 0, "id").unwrap();
        sheet.write_number(1, 0, 1.0).unwrap();
    }
    book.save(&path).unwrap();
    path
}

fn sqlite(dir: &Path) -> PathBuf {
    let path = dir.join("data.sqlite");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(
            "create table users(id integer); insert into users values (1);
             create table orders(id integer); insert into orders values (1);
             create view v as select * from users;",
        )
        .unwrap();
    path
}

fn assert_refused_like_the_real_run(dir: &Path, input: &Path, selector: &[&str]) {
    let real = run(dir, input, selector, &[]);
    assert_eq!(real.status.code(), Some(1), "{}", stderr_of(&real));
    let message = stderr_of(&real).trim_end().to_owned();

    let text = run(dir, input, selector, &["--dry-run"]);
    assert_eq!(text.status.code(), Some(1), "{}", stdout_of(&text));
    assert!(
        stdout_of(&text).contains(&format!("refused: {message}")),
        "{} vs {message}",
        stdout_of(&text)
    );

    let json = run(dir, input, selector, &["--dry-run", "--json"]);
    assert_eq!(json.status.code(), Some(1));
    let plan: Value = serde_json::from_slice(&json.stdout).unwrap();
    let result = &plan["results"][0];
    assert_eq!(result["status"], "refused");
    assert_eq!(result["error"], message);
    assert!(!dir.join("out.json").exists());
}

fn assert_plans_like_the_real_run(dir: &Path, input: &Path, selector: &[&str]) {
    let real = run(dir, input, selector, &[]);
    assert!(real.status.success(), "{}", stderr_of(&real));
    std::fs::remove_file(dir.join("out.json")).unwrap();
    let plan = run(dir, input, selector, &["--dry-run"]);
    assert!(plan.status.success(), "{}", stdout_of(&plan));
    assert!(stdout_of(&plan).contains("would convert"));
    assert!(!dir.join("out.json").exists());
}

#[test]
fn a_missing_xlsx_sheet_name_is_refused_with_the_real_message() {
    let dir = tempfile::tempdir().unwrap();
    let book = xlsx(dir.path());
    for selector in [
        ["--sheet", "nope"],
        ["--table", "nope"],
        ["--sheet", "sheet1"],
        ["--sheet", "My  Sheet"],
        ["--sheet", "9"],
    ] {
        assert_refused_like_the_real_run(dir.path(), &book, &selector);
    }
}

#[test]
fn existing_xlsx_sheets_still_plan() {
    let dir = tempfile::tempdir().unwrap();
    let book = xlsx(dir.path());
    for selector in [
        ["--sheet", "Sheet1"],
        ["--sheet", "My Sheet"],
        ["--sheet", "ünï"],
        ["--table", "it's"],
        ["--sheet", "2"],
    ] {
        assert_plans_like_the_real_run(dir.path(), &book, &selector);
    }
}

#[test]
fn a_missing_sqlite_table_is_refused_with_the_real_message() {
    let dir = tempfile::tempdir().unwrap();
    let db = sqlite(dir.path());
    for selector in [
        ["--table", "nope"],
        ["--sheet", "nope"],
        ["--table", "v"],
        ["--table", "9"],
    ] {
        assert_refused_like_the_real_run(dir.path(), &db, &selector);
    }
}

#[test]
fn existing_sqlite_tables_still_plan() {
    let dir = tempfile::tempdir().unwrap();
    let db = sqlite(dir.path());
    for selector in [
        ["--table", "orders"],
        ["--table", "ORDERS"],
        ["--table", "1"],
    ] {
        assert_plans_like_the_real_run(dir.path(), &db, &selector);
    }
}

#[test]
fn legacy_workbooks_keep_the_documented_unchecked_sheet_name() {
    let dir = tempfile::tempdir().unwrap();
    for fixture in ["xls/plain.xls", "xlsb/one_damaged_sheet.xlsb", "people.ods"] {
        let book = core_fixture(fixture);
        let real = run(dir.path(), &book, &["--sheet", "nope"], &[]);
        assert_eq!(real.status.code(), Some(1), "{fixture}");
        let plan = run(dir.path(), &book, &["--sheet", "nope"], &["--dry-run"]);
        assert!(plan.status.success(), "{fixture}: {}", stdout_of(&plan));
        assert!(stdout_of(&plan).contains("would convert"), "{fixture}");
    }
}

#[test]
fn a_view_is_refused_as_a_view() {
    let dir = tempfile::tempdir().unwrap();
    let db = sqlite(dir.path());
    let plan = run(dir.path(), &db, &["--table", "v"], &["--dry-run"]);
    assert_eq!(plan.status.code(), Some(1));
    assert!(stdout_of(&plan).contains("'v' is a view, and Iqleb converts tables, not views."));
}

#[test]
fn damaged_files_are_left_to_the_real_run() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["damaged.xlsx", "damaged.sqlite"] {
        let path = write_file(dir.path(), name, "not a workbook or a database");
        let plan = run(dir.path(), &path, &["--sheet", "nope"], &["--dry-run"]);
        assert!(plan.status.success(), "{name}: {}", stdout_of(&plan));
        assert!(stdout_of(&plan).contains("would convert"), "{name}");
    }
}

#[test]
fn a_package_with_an_unreadable_sheet_list_is_left_to_the_real_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("truncated.xlsx");
    let workbook = br#"<workbook><sheets><sheet name="a" r:id="rId1""#;
    write_stored_zip(
        &path,
        0,
        &[
            ("[Content_Types].xml", b"<Types/>"),
            ("xl/workbook.xml", workbook),
        ],
    );
    let real = run(dir.path(), &path, &["--sheet", "nope"], &[]);
    assert_eq!(real.status.code(), Some(1));
    let plan = run(dir.path(), &path, &["--sheet", "nope"], &["--dry-run"]);
    assert!(plan.status.success(), "{}", stdout_of(&plan));
    assert!(stdout_of(&plan).contains("would convert"));
}
