use crate::common::{core_fixture, iqleb, run_between, run_on, stderr_of, stdout_of, write_file};
use rusqlite::Connection;
use rust_xlsxwriter::Workbook;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn build_xlsx_with_reserved_and_numeric_names(dir: &Path) -> PathBuf {
    let path = dir.join("test_names.xlsx");
    let mut workbook = Workbook::new();

    let sheet0 = workbook.add_worksheet().set_name("Summary").unwrap();
    sheet0.write_string(0, 0, "id").unwrap();
    sheet0.write_number(1, 0, 42.0).unwrap();

    let sheet1 = workbook.add_worksheet().set_name("all").unwrap();
    sheet1.write_string(0, 0, "reserved").unwrap();

    let sheet2 = workbook.add_worksheet().set_name("0").unwrap();
    sheet2.write_string(0, 0, "numeric").unwrap();

    workbook.save(&path).unwrap();
    path
}

fn build_two_table_sqlite(dir: &Path) -> PathBuf {
    let path = dir.join("test.sqlite");
    let conn = Connection::open(&path).expect("create database");
    conn.execute_batch(
        "CREATE TABLE users (id INTEGER, name TEXT);
         INSERT INTO users VALUES (1, 'Amina');
         CREATE TABLE orders (id INTEGER, total REAL);
         INSERT INTO orders VALUES (10, 9.99);",
    )
    .expect("populate database");
    conn.close().expect("close database");
    path
}

fn build_workbook_with_bad_first_sheet(dir: &Path) -> PathBuf {
    let path = dir.join("bad_first.xlsx");
    let mut workbook = Workbook::new();
    let bad = workbook.add_worksheet().set_name("bad_first").unwrap();
    bad.write_string(0, 0, "duplicate").unwrap();
    bad.write_string(0, 1, "duplicate").unwrap();
    bad.write_number(1, 0, 1.0).unwrap();
    bad.write_number(1, 1, 2.0).unwrap();

    let good = workbook.add_worksheet().set_name("good_second").unwrap();
    good.write_string(0, 0, "id").unwrap();
    good.write_string(0, 1, "value").unwrap();
    good.write_number(1, 0, 10.0).unwrap();
    good.write_string(1, 1, "ok").unwrap();

    workbook.save(&path).unwrap();
    path
}

fn parsed(args: &[&str], path: &Path) -> Value {
    let output = run_on(args, path);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    serde_json::from_slice(&output.stdout).expect("valid JSON stdout")
}

fn entries(listed: &Value) -> Vec<(u64, &str)> {
    let listed = listed.as_array().expect("an array");
    listed
        .iter()
        .map(|entry| {
            (
                entry["index"].as_u64().unwrap(),
                entry["name"].as_str().unwrap(),
            )
        })
        .collect()
}

#[test]
fn list_sheets_xlsx_matches_engine_and_json_mode() {
    let dir = tempfile::tempdir().expect("tempdir");
    let xlsx = build_xlsx_with_reserved_and_numeric_names(dir.path());
    let engine_names = iqleb_core::sheet_names(&xlsx).expect("engine sheet names");
    assert_eq!(engine_names, vec!["Summary", "all", "0"]);
    let output = run_on(&["inspect", "--list-sheets"], &xlsx);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(stdout.contains("format:  Excel (xlsx)"), "stdout: {stdout}");
    assert!(stdout.contains("sheets (3):"), "stdout: {stdout}");
    assert!(stdout.contains("index  name"), "stdout: {stdout}");
    assert!(stdout.contains("0      Summary"), "stdout: {stdout}");
    assert!(stdout.contains("1      all"), "stdout: {stdout}");
    assert!(stdout.contains("2      0"), "stdout: {stdout}");
    let value = parsed(&["inspect", "--list-sheets", "--json"], &xlsx);

    assert!(value.is_object(), "top-level should be an object");
    assert_eq!(value["schemaVersion"], 1);
    assert_eq!(value["version"], 1);
    assert_eq!(value["format"], "xlsx");
    assert_eq!(value["count"], 3);

    assert_eq!(
        entries(&value["sheets"]),
        [(0, "Summary"), (1, "all"), (2, "0")]
    );
    assert_eq!(value["sheetNames"], serde_json::json!(engine_names));
}

#[test]
fn list_sheets_and_inspect_use_decoded_xlsx_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("escaped.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet().set_name("R&D").unwrap();
    sheet.write_string(0, 0, "id").unwrap();
    sheet.write_number(1, 0, 7.0).unwrap();
    workbook.save(&path).unwrap();

    let text = run_on(&["inspect", "--list-sheets"], &path);
    assert!(text.status.success(), "{}", stderr_of(&text));
    assert!(stdout_of(&text).contains("0      R&D"));
    assert!(!stdout_of(&text).contains("&amp;"));

    let value = parsed(&["inspect", "--list-sheets", "--json"], &path);
    assert_eq!(value["sheets"][0]["name"], "R&D");
    assert_eq!(value["sheetNames"][0], "R&D");

    let value = parsed(&["inspect", "--sheet", "R&D", "--json"], &path);
    assert_eq!(value["sheetNames"][0], "R&D");

    let missing = run_on(&["inspect", "--sheet", "Missing"], &path);
    assert!(!missing.status.success());
    assert!(stderr_of(&missing).contains("R&D"));
    assert!(!stderr_of(&missing).contains("&amp;"));
}

#[test]
fn list_tables_sqlite_matches_engine_and_alias() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = build_two_table_sqlite(dir.path());
    let engine_names = iqleb_core::sheet_names(&db).expect("engine table names");
    assert_eq!(engine_names, vec!["users", "orders"]);

    for flag in ["--list-sheets", "--list-tables"] {
        let output = run_on(&["inspect", flag], &db);

        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        let stdout = stdout_of(&output);
        assert!(stdout.contains("format:  SQLite"), "stdout: {stdout}");
        assert!(stdout.contains("tables (2):"), "stdout: {stdout}");
        assert!(stdout.contains("index  name"), "stdout: {stdout}");
        assert!(stdout.contains("0      users"), "stdout: {stdout}");
        assert!(stdout.contains("1      orders"), "stdout: {stdout}");

        let value = parsed(&["inspect", flag, "--json"], &db);

        assert_eq!(value["schemaVersion"], 1);
        assert_eq!(value["version"], 1);
        assert_eq!(value["format"], "sqlite");
        assert_eq!(value["count"], 2);

        for key in ["sheets", "tables"] {
            assert_eq!(entries(&value[key]), [(0, "users"), (1, "orders")], "{key}");
        }
    }
}

#[test]
fn list_sheets_ods_matches_engine() {
    let dir = tempfile::tempdir().expect("tempdir");
    let fixture = core_fixture("people.ods");
    let ods = dir.path().join("people.ods");
    std::fs::copy(&fixture, &ods).expect("copy ods fixture");

    let engine_names = iqleb_core::sheet_names(&ods).expect("engine sheet names");
    assert_eq!(engine_names, vec!["people"]);

    let output = run_on(&["inspect", "--list-sheets"], &ods);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("format:  OpenDocument Spreadsheet"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("sheets (1):"), "stdout: {stdout}");
    assert!(stdout.contains("0      people"), "stdout: {stdout}");

    let value = parsed(&["inspect", "--list-sheets", "--json"], &ods);

    assert_eq!(value["format"], "ods");
    assert_eq!(value["count"], 1);
    assert_eq!(value["sheets"][0]["name"], "people");
}

#[test]
fn problematic_first_data_sheet_still_lists_names_without_sampling() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_workbook_with_bad_first_sheet(dir.path());
    let inspect_output = run_on(&["inspect"], &book);
    assert!(
        !inspect_output.status.success(),
        "normal inspect should fail on bad first sheet data"
    );
    let list_output = run_on(&["inspect", "--list-sheets"], &book);
    assert!(
        list_output.status.success(),
        "list-sheets should succeed on readable workbook metadata: {}",
        stderr_of(&list_output)
    );
    let stdout = stdout_of(&list_output);
    assert!(stdout.contains("bad_first"), "stdout: {stdout}");
    assert!(stdout.contains("good_second"), "stdout: {stdout}");
    let value = parsed(&["inspect", "--list-sheets", "--json"], &book);
    assert_eq!(value["sheets"][0]["name"], "bad_first");
    assert_eq!(value["sheets"][1]["name"], "good_second");
}

#[test]
fn list_sheets_rejects_non_container_formats() {
    let dir = tempfile::tempdir().expect("tempdir");
    let csv = write_file(dir.path(), "data.csv", "a,b\n1,2\n");

    let output = run_on(&["inspect", "--list-sheets"], &csv);

    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("only applies to spreadsheet workbooks"),
        "stderr should mention workbooks: {stderr}"
    );
    assert!(
        stderr.contains("SQLite databases"),
        "stderr should mention sqlite: {stderr}"
    );
}

#[test]
fn the_list_sheets_refusal_names_every_extension_it_lists() {
    let dir = tempfile::tempdir().expect("tempdir");
    let csv = write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let stderr = stderr_of(&run_on(&["inspect", "--list-sheets"], &csv));
    for extension in iqleb_core::INPUT_EXTENSIONS {
        let format = iqleb_core::InputFormat::from_extension(extension).expect("a known extension");
        let named = stderr.contains(&format!(".{extension},"))
            || stderr.contains(&format!(".{extension})"));
        assert_eq!(named, format.has_sheets(), ".{extension}: {stderr}");
    }
}

#[test]
fn list_sheets_conflicts_with_selectors_and_parsing_options() {
    let dir = tempfile::tempdir().expect("tempdir");
    let xlsx = build_xlsx_with_reserved_and_numeric_names(dir.path());

    let conflicting_args = [
        vec!["--sheet", "Summary"],
        vec!["--table", "Summary"],
        vec!["--delimiter", ","],
        vec!["--quote", "'"],
        vec!["--escape", "\\"],
        vec!["--comment", "#"],
        vec!["--no-header"],
        vec!["--all-strings"],
    ];

    for args in conflicting_args {
        let output = iqleb()
            .args(["inspect", "--list-sheets"])
            .args(&args)
            .arg(&xlsx)
            .output()
            .expect("run iqleb");

        assert!(
            !output.status.success(),
            "expected conflict for args: {:?}",
            args
        );
        let stderr = stderr_of(&output);
        assert!(
            stderr.contains("cannot be used with"),
            "stderr for {:?} should indicate conflict: {stderr}",
            args
        );
    }
}

#[test]
fn inspect_refuses_all_for_xlsx_sheets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = build_xlsx_with_reserved_and_numeric_names(dir.path());

    for flag in ["--sheet", "--table"] {
        let refused = run_between(&["inspect"], &path, &[flag, "all"]);
        assert!(!refused.status.success());
        assert!(stderr_of(&refused).contains("--list-sheets"));
    }

    let by_index = run_between(&["inspect"], &path, &["--sheet", "2", "--json"]);
    assert!(by_index.status.success(), "{}", stderr_of(&by_index));
    assert!(stdout_of(&by_index).contains("numeric"));
}

#[test]
fn inspect_refuses_all_for_sqlite_tables() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = build_two_table_sqlite(dir.path());

    let refused = run_between(&["inspect"], &path, &["--table", "all"]);
    assert!(!refused.status.success());
    assert!(stderr_of(&refused).contains("--list-sheets"));
}

fn build_workbook_with_hidden_first_sheet(dir: &Path) -> PathBuf {
    let path = dir.join("hidden_first.xlsx");
    let mut workbook = Workbook::new();
    let lookup = workbook.add_worksheet().set_name("lookup").unwrap();
    lookup.write_string(0, 0, "code").unwrap();
    lookup.write_string(1, 0, "A").unwrap();
    lookup.set_hidden(true);
    let orders = workbook.add_worksheet().set_name("Orders").unwrap();
    orders.write_string(0, 0, "order").unwrap();
    orders.write_number(1, 0, 1.0).unwrap();
    orders.set_active(true);
    workbook.save(&path).unwrap();
    path
}

#[test]
fn list_sheets_marks_hidden_sheets_in_text_and_json() {
    let dir = tempfile::tempdir().unwrap();
    let path = build_workbook_with_hidden_first_sheet(dir.path());

    let text = run_on(&["inspect", "--list-sheets"], &path);
    assert!(text.status.success(), "{}", stderr_of(&text));
    let stdout = stdout_of(&text);
    let line = |name: &str| {
        stdout
            .lines()
            .find(|line| line.contains(name))
            .unwrap_or_else(|| panic!("no {name} line in {stdout}"))
            .to_string()
    };
    assert!(line("lookup").ends_with("worksheet (hidden)"), "{stdout}");
    assert!(line("Orders").ends_with("worksheet"), "{stdout}");

    let value = parsed(&["inspect", "--list-sheets", "--json"], &path);
    assert_eq!(value["schemaVersion"], 1);
    assert_eq!(value["sheets"][0]["name"], "lookup");
    assert_eq!(value["sheets"][0]["hidden"], true);
    assert_eq!(value["sheets"][1]["name"], "Orders");
    assert!(value["sheets"][1].get("hidden").is_none(), "{value}");
    assert_eq!(value["sheetNames"], serde_json::json!(["lookup", "Orders"]));
}

#[test]
fn list_sheets_adds_no_hidden_marker_when_every_sheet_is_visible() {
    let dir = tempfile::tempdir().unwrap();
    let path = build_xlsx_with_reserved_and_numeric_names(dir.path());
    let text = run_on(&["inspect", "--list-sheets"], &path);
    assert!(!stdout_of(&text).contains("hidden"));
    let json = run_on(&["inspect", "--list-sheets", "--json"], &path);
    assert!(!stdout_of(&json).contains("hidden"));
}
