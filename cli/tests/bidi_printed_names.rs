use crate::bidi_output_names::{build_database, CONTROLS};
use crate::common::{run_on, run_on_last, stderr_of, stdout_of};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

fn build_workbook(dir: &Path, sheet: &str, blank: bool) -> PathBuf {
    let path = dir.join("b.xlsx");
    let mut workbook = Workbook::new();
    let first = workbook.add_worksheet().set_name("Data").unwrap();
    first.write_number(0, 0, 1.0).unwrap();
    let named = workbook.add_worksheet().set_name(sheet).unwrap();
    if !blank {
        named.write_number(0, 0, 1.0).unwrap();
    }
    workbook.save(&path).unwrap();
    path
}

fn escaped(control: char) -> String {
    format!("x\\u{{{:X}}}y", control as u32)
}

fn not_found(db: &Path) -> std::process::Output {
    run_on_last(
        &["convert", "--table", "nope", "--to", "csv", "-o"],
        db.with_extension("csv"),
        &["--overwrite"],
        db,
    )
}

#[test]
fn the_not_found_message_escapes_every_listed_control() {
    for control in CONTROLS {
        let dir = tempfile::tempdir().unwrap();
        let db = build_database(dir.path(), &[&format!("x{control}y")]);
        let output = not_found(&db);
        assert!(!output.status.success());
        let stderr = stderr_of(&output);
        assert!(stderr.contains(&escaped(control)), "{stderr}");
        assert!(!stderr.contains(control), "U+{:04X}", control as u32);
    }
}

#[test]
fn list_sheets_escapes_every_listed_control() {
    for control in CONTROLS {
        let dir = tempfile::tempdir().unwrap();
        let db = build_database(dir.path(), &[&format!("x{control}y")]);
        let book = build_workbook(dir.path(), &format!("x{control}y"), false);
        for input in [db, book] {
            let stdout = stdout_of(&run_on(&["inspect", "--list-sheets"], &input));
            assert!(stdout.contains(&escaped(control)), "{stdout}");
            assert!(!stdout.contains(control), "U+{:04X}", control as u32);
        }
    }
}

#[test]
fn the_sheet_skip_line_escapes_a_bidi_control() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_workbook(dir.path(), "x\u{202E}y", true);
    let output = run_on(&["convert", "--sheet", "all", "--to", "csv"], &book);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("sheet 'x\\u{202E}y' skipped: empty"),
        "{stdout}"
    );
    assert!(!stdout.contains('\u{202E}'));
}

#[test]
fn a_user_typed_sheet_name_is_escaped_in_the_sheet_not_found_message() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_workbook(dir.path(), "Other", false);
    let output = run_on(
        &["convert", "--sheet", "no\u{202E}pe", "--to", "csv"],
        &book,
    );
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(stderr.contains("no\\u{202E}pe"), "{stderr}");
    assert!(!stderr.contains('\u{202E}'));
}

#[test]
fn right_to_left_letters_and_joiners_are_printed_unchanged() {
    let names = [
        "فاتورة",
        "חשבונית",
        "abc שלום def",
        "👨\u{200D}👩\u{200D}👧",
        "می\u{200C}خواهم",
        "e\u{0301}",
    ];
    for name in names {
        let dir = tempfile::tempdir().unwrap();
        let db = build_database(dir.path(), &[name]);
        let listed = stdout_of(&run_on(&["inspect", "--list-sheets"], &db));
        assert!(listed.contains(name), "{listed}");
        let missing = stderr_of(&not_found(&db));
        assert!(missing.contains(name), "{missing}");
    }
}

#[test]
fn json_listing_keeps_the_exact_name() {
    let dir = tempfile::tempdir().unwrap();
    let db = build_database(dir.path(), &["x\u{202E}y"]);
    let output = run_on(&["inspect", "--list-sheets", "--json"], &db);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["tables"][0]["name"], "x\u{202E}y");
    assert!(stdout_of(&output).contains('\u{202E}'));
}
