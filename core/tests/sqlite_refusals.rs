use crate::common::options::options_for;
use crate::common::sqlite::{jsonl_rows, write_db};
use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};
use rusqlite::Connection;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const LIMIT_INPUT: &str = "IQLEB_SQLITE_LIMIT_INPUT";

const LIMIT_ACTION: &str = "IQLEB_SQLITE_LIMIT_ACTION";

const LIMIT_KEY: &str = "IQLEB_SQLITE_TEST_BATCH_LIMIT";

const LIMIT_MARK: &str = "LIMIT-RESULT:";

fn under_batch_limit(test: &str, action: &str, limit: usize, sql: &str) -> String {
    if let Ok(input) = env::var(LIMIT_INPUT) {
        let input = PathBuf::from(input);
        let outcome = if env::var(LIMIT_ACTION).as_deref() == Ok("inspect") {
            iqleb_core::inspect(&input, None).map(|_| ())
        } else {
            let options = options_for(OutputFormat::Csv);
            convert(&input, &input.with_extension("csv"), &options, |_| {}).map(|_| ())
        };
        let line = match outcome {
            Ok(()) => "ok".to_string(),
            Err(error) => format!("{}: {error}", error.kind()),
        };
        println!("{LIMIT_MARK}{line}");
        std::process::exit(0);
    }
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "limited.sqlite", sql);
    let output = Command::new(env::current_exe().expect("test binary path"))
        .args(["--exact", test, "--include-ignored", "--nocapture"])
        .env(LIMIT_INPUT, &db)
        .env(LIMIT_ACTION, action)
        .env(LIMIT_KEY, limit.to_string())
        .output()
        .expect("spawn limited child");
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .find_map(|line| line.strip_prefix(LIMIT_MARK))
        .unwrap_or_else(|| panic!("child reported nothing: {stdout}"))
        .to_string()
}

fn assert_needs_memory(result: &str, column: &str) {
    assert!(result.starts_with("needs-memory: "), "{result}");
    assert!(
        result.contains("'t'") && result.contains(&format!("'{column}'")),
        "{result}"
    );
}

const ONE_BIG_GENERATED: &str = "
    CREATE TABLE t (a INTEGER, big BLOB GENERATED ALWAYS AS (zeroblob(2000000)) VIRTUAL);
    INSERT INTO t (a) VALUES (1), (2), (3);
";

#[test]
fn a_generated_value_over_the_batch_limit_is_refused_naming_table_and_column() {
    let result = under_batch_limit(
        "sqlite_refusals::a_generated_value_over_the_batch_limit_is_refused_naming_table_and_column",
        "convert",
        1_000_000,
        ONE_BIG_GENERATED,
    );
    assert_needs_memory(&result, "big");
}

#[test]
fn generated_values_that_together_pass_the_batch_limit_are_refused() {
    let result = under_batch_limit(
        "sqlite_refusals::generated_values_that_together_pass_the_batch_limit_are_refused",
        "convert",
        1_000_000,
        "CREATE TABLE t (a INTEGER,
            g0 BLOB GENERATED ALWAYS AS (zeroblob(600000)) VIRTUAL,
            g1 BLOB GENERATED ALWAYS AS (zeroblob(600000)) VIRTUAL,
            g2 BLOB GENERATED ALWAYS AS (zeroblob(600000)) VIRTUAL);
         INSERT INTO t (a) VALUES (1), (2);",
    );
    assert_needs_memory(&result, "g1");
}

#[test]
fn a_stored_value_over_the_batch_limit_is_refused_naming_table_and_column() {
    let result = under_batch_limit(
        "sqlite_refusals::a_stored_value_over_the_batch_limit_is_refused_naming_table_and_column",
        "convert",
        1_000_000,
        "CREATE TABLE t (a INTEGER, body TEXT);
         INSERT INTO t VALUES (1, 'x'), (2, replace(hex(zeroblob(1500000)), '0', 'ab'));",
    );
    assert_needs_memory(&result, "body");
}

#[test]
fn inspecting_a_table_with_an_oversized_generated_value_is_refused() {
    let result = under_batch_limit(
        "sqlite_refusals::inspecting_a_table_with_an_oversized_generated_value_is_refused",
        "inspect",
        1_000_000,
        ONE_BIG_GENERATED,
    );
    assert_needs_memory(&result, "big");
}

#[test]
fn many_rows_under_the_batch_limit_convert_in_several_batches() {
    let result = under_batch_limit(
        "sqlite_refusals::many_rows_under_the_batch_limit_convert_in_several_batches",
        "convert",
        1_000_000,
        "CREATE TABLE t (a INTEGER, g BLOB GENERATED ALWAYS AS (zeroblob(100000)) VIRTUAL);
         WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 60)
         INSERT INTO t (a) SELECT n FROM seq;",
    );
    assert_eq!(result, "ok");
}

#[test]
fn an_ordinary_generated_column_converts_like_a_stored_one() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "ordinary.sqlite",
        "CREATE TABLE t (a INTEGER, b TEXT, c TEXT GENERATED ALWAYS AS (b || '-' || a) VIRTUAL);
         INSERT INTO t (a, b) VALUES (1, 'x'), (2, 'y');",
    );
    let rows = jsonl_rows(&db);
    assert_eq!(rows[0]["c"], "x-1");
    assert_eq!(rows[1]["c"], "y-2");
}

fn wide_oversized_sql(columns: usize, rows: usize, big_column: usize, big_row: usize) -> String {
    let names: Vec<String> = (0..columns)
        .map(|i| {
            let kind = if i == big_column { "BLOB" } else { "INTEGER" };
            format!("c{i} {kind}")
        })
        .collect();
    let values: Vec<String> = (0..columns)
        .map(|i| {
            if i == big_column {
                format!("CASE WHEN n = {big_row} THEN zeroblob(2000000) END")
            } else {
                "n".to_string()
            }
        })
        .collect();
    format!(
        "CREATE TABLE t ({});
         WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < {rows})
         INSERT INTO t SELECT {} FROM seq;",
        names.join(", "),
        values.join(", ")
    )
}

fn refusal_in_wide_table(
    test: &str,
    columns: usize,
    rows: usize,
    big_column: usize,
    big_row: usize,
) -> (String, std::time::Duration) {
    let start = std::time::Instant::now();
    let result = under_batch_limit(
        test,
        "convert",
        1_000_000,
        &wide_oversized_sql(columns, rows, big_column, big_row),
    );
    (result, start.elapsed())
}

#[test]
fn an_oversized_first_row_in_a_wide_table_is_refused_without_rescanning_every_column() {
    let (result, elapsed) = refusal_in_wide_table(
        "sqlite_refusals::an_oversized_first_row_in_a_wide_table_is_refused_without_rescanning_every_column",
        1500,
        3000,
        1499,
        1,
    );
    assert_needs_memory(&result, "c1499");
    assert!(elapsed < std::time::Duration::from_secs(60), "{elapsed:?}");
}

#[test]
fn an_oversized_late_row_in_a_wide_table_names_its_column_without_rescanning() {
    let (result, _) = refusal_in_wide_table(
        "sqlite_refusals::an_oversized_late_row_in_a_wide_table_names_its_column_without_rescanning",
        1500,
        300,
        1200,
        290,
    );
    assert_needs_memory(&result, "c1200");
}

#[test]
fn a_value_sqlite_refuses_is_named_by_table_and_column() {
    let result = under_batch_limit(
        "sqlite_refusals::a_value_sqlite_refuses_is_named_by_table_and_column",
        "convert",
        1_000_000,
        "CREATE TABLE t (a INTEGER, early BLOB, late BLOB);
         INSERT INTO t VALUES (1, NULL, NULL), (2, NULL, zeroblob(1500000));",
    );
    assert_needs_memory(&result, "late");
}

fn unreadable_tables_db(dir: &Path) -> PathBuf {
    let db = write_db(
        dir,
        "unreadable.sqlite",
        "CREATE VIRTUAL TABLE f4c USING fts4(content=\"\", a);
         INSERT INTO f4c(docid, a) VALUES (1, 'secret');
         CREATE TABLE shapes (a REAL, g REAL GENERATED ALWAYS AS (abs(a)) VIRTUAL);
         INSERT INTO shapes (a) VALUES (4.0);
         CREATE TABLE plain (id INTEGER PRIMARY KEY, a);
         INSERT INTO plain VALUES (1, 'zz');",
    );
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "PRAGMA writable_schema = ON;
         UPDATE sqlite_master SET sql = replace(sql, 'abs(', 'nosuchfn(') WHERE name = 'shapes';",
    )
    .unwrap();
    conn.close().unwrap();
    db
}

fn table_refusals(db: &Path, table: &str) -> (String, String) {
    let selector = Some(SheetSelector::Name(table.to_string()));
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: selector.clone(),
        ..Default::default()
    };
    let converted = convert(db, &db.with_extension("csv"), &options, |_| {}).unwrap_err();
    let inspected = iqleb_core::inspect(db, selector.as_ref()).unwrap_err();
    (converted.to_string(), inspected.to_string())
}

#[test]
fn a_contentless_fts4_table_is_refused_naming_the_table_and_that_its_content_is_not_stored() {
    let dir = tempfile::tempdir().unwrap();
    let db = unreadable_tables_db(dir.path());

    let (converted, inspected) = table_refusals(&db, "f4c");
    for message in [converted, inspected] {
        assert!(message.contains("table 'f4c' can't be read"), "{message}");
        assert!(message.contains("content is not stored"), "{message}");
        assert!(message.ends_with("SQL logic error"), "{message}");
    }
}

#[test]
fn a_table_whose_rows_sqlite_cannot_evaluate_is_refused_naming_the_table() {
    let dir = tempfile::tempdir().unwrap();
    let db = unreadable_tables_db(dir.path());

    let (converted, inspected) = table_refusals(&db, "shapes");
    for message in [converted, inspected] {
        assert!(
            message.contains("table 'shapes' can't be read"),
            "{message}"
        );
        assert!(
            message.ends_with("unknown function: nosuchfn()"),
            "{message}"
        );
    }
}

#[test]
fn a_readable_table_next_to_unreadable_ones_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let db = unreadable_tables_db(dir.path());

    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(SheetSelector::Name("plain".to_string())),
        ..Default::default()
    };
    let output = db.with_extension("csv");
    convert(&db, &output, &options, |_| {}).unwrap();
    assert_eq!(std::fs::read_to_string(output).unwrap(), "id,a\n1,zz\n");
}

#[test]
fn a_missing_table_in_a_three_thousand_table_database_names_three_and_counts_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.sqlite");
    let conn = Connection::open(&path).unwrap();
    for i in 0..3000 {
        conn.execute_batch(&format!("CREATE TABLE \"t{i:05}_{}\" (a);", "y".repeat(80)))
            .unwrap();
    }
    conn.close().unwrap();

    let missing =
        iqleb_core::inspect(&path, Some(&SheetSelector::Name("nope".into()))).unwrap_err();
    let cut = format!(
        "{}…",
        format!("t{:05}_{}", 0, "y".repeat(80))
            .chars()
            .take(64)
            .collect::<String>()
    );
    let second = cut.replacen("t00000", "t00001", 1);
    let third = cut.replacen("t00000", "t00002", 1);
    assert_eq!(
        missing.to_string(),
        format!(
            "Table 'nope' not found. This database contains: {cut}, {second}, {third} and 2997 more ('iqleb inspect <file> --list-tables' lists them all on the command line)."
        )
    );
}

const TWO_MIB: usize = 2 * 1024 * 1024;

const OVER_TWO_MIB: &str = "SQLite column 'big' of table 't' requires more than the 2 MiB limit";

fn generated_of(bytes: usize) -> String {
    format!(
        "CREATE TABLE t (a INTEGER, big BLOB GENERATED ALWAYS AS (zeroblob({bytes})) VIRTUAL);
         INSERT INTO t (a) VALUES (1);"
    )
}

#[test]
fn a_generated_value_just_over_the_limit_is_refused_without_a_made_up_size() {
    let result = under_batch_limit(
        "sqlite_refusals::a_generated_value_just_over_the_limit_is_refused_without_a_made_up_size",
        "convert",
        TWO_MIB,
        &generated_of(TWO_MIB + 200_000),
    );
    assert!(result.starts_with("needs-memory: "), "{result}");
    assert!(result.contains(OVER_TWO_MIB), "{result}");
}

#[test]
fn a_generated_value_far_over_the_limit_is_refused_without_a_made_up_size() {
    let result = under_batch_limit(
        "sqlite_refusals::a_generated_value_far_over_the_limit_is_refused_without_a_made_up_size",
        "convert",
        TWO_MIB,
        &generated_of(9 * TWO_MIB),
    );
    assert!(result.starts_with("needs-memory: "), "{result}");
    assert!(result.contains(OVER_TWO_MIB), "{result}");
}

#[test]
fn inspecting_a_generated_value_over_the_limit_says_more_than_the_limit() {
    let result = under_batch_limit(
        "sqlite_refusals::inspecting_a_generated_value_over_the_limit_says_more_than_the_limit",
        "inspect",
        TWO_MIB,
        &generated_of(5 * TWO_MIB),
    );
    assert!(result.contains(OVER_TWO_MIB), "{result}");
}

#[test]
fn a_stored_value_over_the_limit_says_more_than_the_limit() {
    let result = under_batch_limit(
        "sqlite_refusals::a_stored_value_over_the_limit_says_more_than_the_limit",
        "convert",
        TWO_MIB,
        "CREATE TABLE t (a INTEGER, big BLOB);
         INSERT INTO t VALUES (1, zeroblob(3000000));",
    );
    assert!(result.contains(OVER_TWO_MIB), "{result}");
}

#[test]
fn a_generated_value_just_under_the_limit_still_converts() {
    let result = under_batch_limit(
        "sqlite_refusals::a_generated_value_just_under_the_limit_still_converts",
        "convert",
        TWO_MIB,
        &generated_of(TWO_MIB - 1),
    );
    assert_eq!(result, "ok");
}

#[test]
fn a_generated_value_exactly_at_the_limit_still_converts() {
    let result = under_batch_limit(
        "sqlite_refusals::a_generated_value_exactly_at_the_limit_still_converts",
        "convert",
        TWO_MIB,
        &generated_of(TWO_MIB),
    );
    assert_eq!(result, "ok");
}

#[test]
fn generated_values_that_together_equal_the_limit_still_convert() {
    let half = TWO_MIB / 2;
    let result = under_batch_limit(
        "sqlite_refusals::generated_values_that_together_equal_the_limit_still_convert",
        "convert",
        TWO_MIB,
        &format!(
            "CREATE TABLE t (a INTEGER,
                g0 BLOB GENERATED ALWAYS AS (zeroblob({half})) VIRTUAL,
                g1 BLOB GENERATED ALWAYS AS (zeroblob({half})) VIRTUAL);
             INSERT INTO t (a) VALUES (1);"
        ),
    );
    assert_eq!(result, "ok");
}
