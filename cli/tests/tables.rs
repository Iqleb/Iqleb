use crate::common::{
    iqleb, listing, run_between, run_on, run_on_last, run_on_two, stderr_of, stdout_of, write_file,
};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

fn build_two_table_database(dir: &Path) -> PathBuf {
    let path = dir.join("shop.sqlite");
    let conn = Connection::open(&path).expect("create database");
    conn.execute_batch(
        "CREATE TABLE users (id INTEGER, name TEXT);
         INSERT INTO users VALUES (1, 'Amina'), (2, 'Omar');
         CREATE TABLE orders (id INTEGER, total REAL);
         INSERT INTO orders VALUES (10, 9.99);",
    )
    .expect("populate database");
    conn.close().expect("close database");
    path
}

#[test]
fn selected_inputs_survive_table_fanout_conflicts() {
    for jobs in ["1", "4"] {
        let dir = tempfile::tempdir().unwrap();
        let db = build_two_table_database(dir.path());
        let victim = write_file(dir.path(), "shop-users.csv", "id,name\n999,original\n");
        let before = std::fs::read(&db).unwrap();
        let result = iqleb()
            .args([
                "convert", "--table", "all", "--to", "csv", "--json", "--jobs", jobs,
            ])
            .args([&db, &victim])
            .output()
            .unwrap();
        assert_eq!(std::fs::read(&db).unwrap(), before);
        assert_eq!(std::fs::read(&victim).unwrap(), b"id,name\n999,original\n");
        assert!(!dir.path().join("shop-orders.csv").exists());
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(stderr_of(&result).contains("would overwrite selected input"));
    }
}

fn build_digit_named_database(dir: &Path) -> PathBuf {
    let path = dir.join("digits.sqlite");
    let conn = Connection::open(&path).expect("create database");
    for name in ["2", "0", "1", "2024"] {
        conn.execute_batch(&format!(
            "CREATE TABLE \"{name}\" (label TEXT); INSERT INTO \"{name}\" VALUES ('table {name}');"
        ))
        .expect("populate database");
    }
    conn.close().expect("close database");
    path
}

#[test]
fn an_all_digit_table_value_selects_the_table_with_that_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = build_digit_named_database(dir.path());
    for name in ["2", "0", "1", "2024"] {
        let converted = run_on(&["convert", "--table", name, "--to", "csv", "-o", "-"], &db);
        assert!(converted.status.success(), "{}", stderr_of(&converted));
        assert_eq!(stdout_of(&converted), format!("label\ntable {name}\n"));
        let inspected = run_on(&["inspect", "--json", "--table", name], &db);
        assert!(inspected.status.success(), "{}", stderr_of(&inspected));
        let value: serde_json::Value = serde_json::from_slice(&inspected.stdout).unwrap();
        assert_eq!(value["inspectedSheet"], name);
    }
    let missing = run_on(&["convert", "--table", "7", "--to", "csv", "-o", "-"], &db);
    assert!(!missing.status.success());
    assert!(stderr_of(&missing).contains("out of range"));
}

#[test]
fn inspect_names_the_table_chosen_by_name_index_or_default() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = build_two_table_database(dir.path());

    for (args, expected) in [
        (vec!["--table", "orders"], "orders"),
        (vec!["--table", "ORDERS"], "orders"),
        (vec!["--table", "1"], "orders"),
        (vec!["--table", "0"], "users"),
        (vec![], "users"),
    ] {
        let json = run_between(&["inspect", "--json"], &db, &args);
        assert!(json.status.success(), "stderr: {}", stderr_of(&json));
        let value: serde_json::Value = serde_json::from_slice(&json.stdout).expect("json");
        assert_eq!(value["inspectedSheet"], expected, "{args:?}");

        let text = run_between(&["inspect"], &db, &args);
        assert!(text.status.success(), "stderr: {}", stderr_of(&text));
        assert!(
            stdout_of(&text)
                .lines()
                .any(|line| line == format!("table:   {expected}")),
            "{args:?}: {}",
            stdout_of(&text)
        );
    }
}

#[test]
fn table_all_writes_one_output_per_table() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = build_two_table_database(dir.path());

    let output = run_between(&["convert"], &db, &["--table", "all", "--to", "csv"]);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("shop-users.csv")).unwrap(),
        "id,name\n1,Amina\n2,Omar\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("shop-orders.csv")).unwrap(),
        "id,total\n10,9.99\n"
    );
    assert!(
        stdout_of(&output).contains("2 tables converted"),
        "summary: {}",
        stdout_of(&output)
    );
}

#[test]
fn table_all_skips_full_text_index_storage() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("fts.sqlite");
    let conn = Connection::open(&db).expect("create database");
    conn.execute_batch(
        "CREATE VIRTUAL TABLE docs USING fts5(title, body);
         INSERT INTO docs VALUES ('hello', 'world');
         CREATE TABLE plain (x);
         INSERT INTO plain VALUES (1);",
    )
    .expect("populate database");
    conn.close().expect("close database");

    let inspected = run_on(&["inspect", "--list-tables", "--json"], &db);
    assert!(
        inspected.status.success(),
        "stderr: {}",
        stderr_of(&inspected)
    );
    let parsed: serde_json::Value = serde_json::from_slice(&inspected.stdout).expect("json");
    assert_eq!(parsed["sheetNames"], serde_json::json!(["docs", "plain"]));

    let out = dir.path().join("out");
    let output = run_on_last(
        &["convert"],
        &db,
        &["--table", "all", "--to", "csv", "--output-dir"],
        &out,
    );

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(
        stdout_of(&output).contains("2 tables converted"),
        "summary: {}",
        stdout_of(&output)
    );
    assert_eq!(listing(&out), ["fts-docs.csv", "fts-plain.csv"]);
}

#[test]
fn table_and_sheet_are_the_same_selector() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = build_two_table_database(dir.path());

    for (flag, out) in [("--table", "by-table.csv"), ("--sheet", "by-sheet.csv")] {
        let output = run_on_last(
            &["convert"],
            &db,
            &[flag, "orders", "--to", "csv", "-o"],
            dir.path().join(out),
        );
        assert!(output.status.success(), "{flag}: {}", stderr_of(&output));
        assert_eq!(
            std::fs::read_to_string(dir.path().join(out)).unwrap(),
            "id,total\n10,9.99\n",
            "{flag}"
        );
    }
}

#[test]
fn an_unknown_table_fails_with_the_tables_that_exist() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = build_two_table_database(dir.path());

    let output = run_between(&["convert"], &db, &["--table", "customers", "--to", "csv"]);

    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("Table 'customers' not found"),
        "message should name the table: {stderr}"
    );
    assert!(
        stderr.contains("users, orders"),
        "message should list what exists: {stderr}"
    );
    assert!(
        !dir.path().join("shop.csv").exists(),
        "nothing should be written"
    );
}

#[test]
fn inspect_lists_tables_by_that_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = build_two_table_database(dir.path());

    let output = run_on(&["inspect"], &db);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("tables:  users, orders"),
        "inspect should list the tables: {stdout}"
    );
    assert!(
        !stdout.contains("sheets:"),
        "a database has tables, not sheets: {stdout}"
    );
    let json = run_between(&["inspect"], &db, &["--json"]);
    let parsed: serde_json::Value = serde_json::from_slice(&json.stdout).expect("json");
    assert_eq!(parsed["sheetNames"], serde_json::json!(["users", "orders"]));
    assert_eq!(parsed["format"], serde_json::json!("sqlite"));
}

fn build_control_table_database(dir: &Path) -> PathBuf {
    let path = dir.join("tables.sqlite");
    let conn = Connection::open(&path).expect("create database");
    conn.execute_batch(
        "CREATE TABLE \"accounts\u{1b}[31m\ttab\rcr\" (id INTEGER);
         INSERT INTO \"accounts\u{1b}[31m\ttab\rcr\" VALUES (1);",
    )
    .expect("populate database");
    conn.close().expect("close database");
    path
}

#[test]
fn batch_missing_table_error_escapes_control_characters_like_single_file() {
    let dir = tempfile::tempdir().unwrap();
    let db = build_control_table_database(dir.path());
    let csv = write_file(dir.path(), "good.csv", "id,name\n1,Amina\n");
    let single = run_on_two(
        &["convert", "--table", "missing", "--to", "jsonl", "-o"],
        dir.path().join("single.jsonl"),
        &db,
    );
    let batch = iqleb()
        .args(["convert", "--table", "missing", "--to", "jsonl"])
        .args([&db, &csv])
        .output()
        .unwrap();
    assert_eq!(single.status.code(), Some(1));
    assert_eq!(batch.status.code(), Some(1));
    let detail = "This database contains: accounts\\u{1B}[31m\\ttab\\rcr.";
    assert!(stderr_of(&single).contains(detail));
    let batch_stderr = stderr_of(&batch);
    assert!(batch_stderr.contains(detail));
    assert!(batch_stderr.contains("2 of 2 conversions failed."));
    assert!(batch
        .stderr
        .iter()
        .all(|byte| *byte == b'\n' || !byte.is_ascii_control()));

    let json = iqleb()
        .args(["convert", "--table", "missing", "--to", "jsonl", "--json"])
        .args([&db, &csv])
        .output()
        .unwrap();
    assert_eq!(json.status.code(), Some(1));
    let summary: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert!(summary
        .to_string()
        .contains("accounts\\u001b[31m\\ttab\\rcr"));
    assert_eq!(summary["failed"], 2);
}

#[cfg(windows)]
#[test]
fn table_all_keeps_lowercase_expansion_table_names_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("book.db");
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE \"\u{130}\" (n INTEGER);
         INSERT INTO \"\u{130}\" VALUES (111);
         CREATE TABLE \"i\u{307}\" (n INTEGER);
         INSERT INTO \"i\u{307}\" VALUES (222);",
    )
    .unwrap();
    conn.close().unwrap();
    let output = run_on(
        &["convert", "--table", "all", "--to", "csv", "--jobs", "1"],
        &db,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        std::fs::read(dir.path().join("book-\u{130}.csv")).unwrap(),
        b"n\n111\n"
    );
    assert_eq!(
        std::fs::read(dir.path().join("book-i\u{307}.csv")).unwrap(),
        b"n\n222\n"
    );
}

#[test]
fn an_unreadable_table_is_named_in_the_all_tables_failure_line() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("virt.db");
    let conn = Connection::open(&db).expect("create database");
    conn.execute_batch(
        "CREATE VIRTUAL TABLE f4c USING fts4(content=\"\", a);
         INSERT INTO f4c(docid, a) VALUES (1, 'secret');
         CREATE TABLE plain (id INTEGER PRIMARY KEY, a);
         INSERT INTO plain VALUES (1, 'zz');",
    )
    .expect("populate database");
    conn.close().expect("close database");
    let out = dir.path().join("out");

    let result = run_on_two(
        &["convert", "--table", "all", "--to", "csv", "--output-dir"],
        &out,
        &db,
    );

    assert!(!result.status.success());
    let stderr = stderr_of(&result);
    assert!(stderr.contains("table 'f4c' can't be read"), "{stderr}");
    assert!(stderr.contains("1 of 2 conversions failed"), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(out.join("virt-plain.csv")).unwrap(),
        "id,a\n1,zz\n"
    );
}

#[test]
fn a_missing_table_refusal_stays_bounded_in_text_and_json() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("many.sqlite");
    let conn = Connection::open(&db).unwrap();
    for i in 0..3000 {
        conn.execute_batch(&format!("CREATE TABLE \"t{i:05}_{}\" (a);", "y".repeat(50)))
            .unwrap();
    }
    conn.close().unwrap();

    for json in [false, true] {
        let mut command = iqleb();
        command
            .arg("convert")
            .arg(&db)
            .args(["--table", "nope", "--to", "csv"]);
        if json {
            command.arg("--json");
        }
        let output = command.output().expect("run iqleb");
        let stderr = format!("{}{}", stdout_of(&output), stderr_of(&output));
        assert!(!output.status.success(), "{stderr}");
        assert!(output.stdout.len() + output.stderr.len() < 1200, "{stderr}");
        assert!(stderr.contains("and 2997 more"), "{stderr}");
        assert!(stderr.contains("--list-tables"), "{stderr}");
    }
}
