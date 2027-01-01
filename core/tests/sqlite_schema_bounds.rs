use crate::common::options::options_for;
use iqleb_core::{sheet_names, table_names_within, IqlebError};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::time::Duration;

const OBJECT_LIMIT: usize = 60_000;
const ROW_LIMIT: usize = 150_000;

type Row = (&'static str, String, String, i64, Option<String>);

#[derive(Clone, Copy)]
enum Shape {
    Tables,
    Mixed,
}

fn forge(dir: &Path, name: &str, setup: &str, rows: impl IntoIterator<Item = Row>) -> PathBuf {
    let path = dir.join(name);
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(setup).unwrap();
    conn.execute_batch("PRAGMA writable_schema = ON; BEGIN")
        .unwrap();
    let mut insert = conn
        .prepare("INSERT INTO sqlite_master VALUES (?1, ?2, ?3, ?4, ?5)")
        .unwrap();
    for row in rows {
        insert.execute(row).unwrap();
    }
    drop(insert);
    conn.execute_batch("COMMIT").unwrap();
    path
}

fn unrooted(kind: &'static str, name: String, sql: String) -> Row {
    (kind, name.clone(), name, 0, Some(sql))
}

fn plain_table(name: String) -> Row {
    let sql = format!("CREATE TABLE \"{name}\" (a)");
    unrooted("table", name, sql)
}

fn database_with_schema_objects(dir: &Path, shape: Shape, count: usize) -> PathBuf {
    forge(
        dir,
        &format!("schema-{}-{count}.sqlite", shape as u8),
        "CREATE TABLE t (a, b); INSERT INTO t VALUES (1, 2);",
        (1..count).map(|i| {
            if matches!(shape, Shape::Mixed) && i % 2 == 0 {
                let sql = format!("CREATE VIEW x{i} AS SELECT * FROM t");
                unrooted("view", format!("x{i}"), sql)
            } else {
                plain_table(format!("x{i}"))
            }
        }),
    )
}

fn listed(path: &Path) -> Result<Vec<String>, IqlebError> {
    table_names_within(path, Duration::MAX)
}

fn refused(path: &Path) -> IqlebError {
    match listed(path) {
        Err(error @ IqlebError::ReadFailed { .. }) => error,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn assert_tagged(error: &IqlebError) {
    let fields = error.fields();
    assert!(
        fields.contains(&("detailTag", "sqlite-schema-too-large".to_string())),
        "{fields:?}"
    );
}

fn refusal(path: &Path) -> String {
    refused(path).to_string()
}

fn database_from(dir: &Path, name: &str, script: &str) -> PathBuf {
    let path = dir.join(name);
    Connection::open(&path)
        .unwrap()
        .execute_batch(script)
        .unwrap();
    path
}

fn names_from_the_engine(path: &Path) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT name FROM pragma_table_list WHERE schema = 'main' \
             AND type IN ('table', 'virtual') AND name != 'ghost' \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'",
        )
        .unwrap();
    let mut names: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    names.sort();
    names
}

#[test]
fn a_schema_at_the_object_limit_is_listed_and_one_past_it_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let at_limit = database_with_schema_objects(dir.path(), Shape::Tables, OBJECT_LIMIT);
    assert_eq!(listed(&at_limit).unwrap().len(), OBJECT_LIMIT);
    let past = database_with_schema_objects(dir.path(), Shape::Tables, OBJECT_LIMIT + 1);
    let error = refused(&past);
    assert_tagged(&error);
    assert!(
        error
            .to_string()
            .contains("counts as 60,001 schema objects"),
        "{error}"
    );
    assert!(error.to_string().contains("at most 60,000"));
}

#[test]
fn a_schema_slightly_past_the_limit_still_names_its_count() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_with_schema_objects(dir.path(), Shape::Tables, 100_000);
    let message = refusal(&path);
    assert!(
        message.contains("counts as 100,000 schema objects"),
        "{message}"
    );
}

fn rows_then_a_malformed_row(dir: &Path, name: &str, good_rows: usize) -> PathBuf {
    let malformed = (
        "index",
        "sqlite_autoindex_zz_1".to_owned(),
        "zz".to_owned(),
        999_999_999,
        None,
    );
    forge(
        dir,
        name,
        "CREATE TABLE t (a, b)",
        (1..good_rows)
            .map(|i| plain_table(format!("x{i}")))
            .chain([malformed]),
    )
}

#[test]
fn a_schema_that_loads_within_the_row_limit_reaches_its_last_row() {
    let dir = tempfile::tempdir().unwrap();
    let path = rows_then_a_malformed_row(dir.path(), "within.sqlite", ROW_LIMIT - 1);
    let message = listed(&path).unwrap_err().to_string();
    assert!(message.contains("probably damaged"), "{message}");
}

#[test]
fn a_schema_past_the_row_limit_is_refused_before_its_last_row_is_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let path = rows_then_a_malformed_row(dir.path(), "past.sqlite", ROW_LIMIT + 400);
    let error = refused(&path);
    assert_tagged(&error);
    let message = error.to_string();
    assert!(
        message.contains("its schema has more than 150,000 entries"),
        "{message}"
    );
}

#[test]
fn shadow_and_internal_tables_stay_hidden_and_look_alikes_stay_listed() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_from(
        dir.path(),
        "shadows.sqlite",
        "CREATE VIRTUAL TABLE docs USING fts5(body);
         CREATE VIRTUAL TABLE spans USING rtree(id, lo, hi);
         CREATE TABLE docs_notes (x);
         CREATE TABLE docs_data_extra (x);
         CREATE TABLE spans_node_2 (x);
         CREATE TABLE plain_data (x);
         CREATE TABLE seq (id INTEGER PRIMARY KEY AUTOINCREMENT, v);
         CREATE VIEW docs_view AS SELECT * FROM plain_data;
         ANALYZE;",
    );
    assert_eq!(
        sheet_names(&path).unwrap(),
        vec![
            "docs",
            "spans",
            "docs_notes",
            "docs_data_extra",
            "spans_node_2",
            "plain_data",
            "seq"
        ]
    );
}

#[test]
fn a_table_named_with_the_refusal_words_is_listed() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_from(
        dir.path(),
        "words.sqlite",
        "CREATE TABLE \"its schema has more than 150,000 entries\" (x);
         CREATE TABLE \"counts as 60,001 schema objects\" (x);",
    );
    assert_eq!(
        sheet_names(&path).unwrap(),
        vec![
            "its schema has more than 150,000 entries",
            "counts as 60,001 schema objects"
        ]
    );
}

#[test]
fn trailing_bytes_and_a_missing_module_list_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_with_schema_objects(dir.path(), Shape::Tables, 5);
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master VALUES ('table', 'ghost', 'ghost', 0,
             'CREATE VIRTUAL TABLE ghost USING nosuchmodule()');",
    )
    .unwrap();
    drop(conn);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend_from_slice(b"trailing bytes \xe2\x82");
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(
        sheet_names(&path).unwrap(),
        vec!["t", "x1", "x2", "x3", "x4"]
    );
}

#[test]
fn a_damaged_schema_keeps_the_damaged_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_with_schema_objects(dir.path(), Shape::Tables, 5);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[100..400].fill(0xff);
    std::fs::write(&path, bytes).unwrap();
    let message = refusal_or_invalid(&path);
    assert!(message.contains("probably damaged"), "{message}");
    assert!(!message.contains("schema objects"), "{message}");
}

#[test]
fn a_folder_given_as_the_database_keeps_its_own_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let message = sheet_names(dir.path()).unwrap_err().to_string();
    assert!(!message.contains("schema objects"), "{message}");
}

fn refusal_or_invalid(path: &Path) -> String {
    sheet_names(path).unwrap_err().to_string()
}

#[test]
fn reading_rows_after_the_listing_is_not_stopped_by_the_schema_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rows.sqlite");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE big (n INTEGER);
         WITH RECURSIVE r(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM r WHERE n < 1000000)
         INSERT INTO big SELECT n FROM r;",
    )
    .unwrap();
    drop(conn);
    let output = dir.path().join("rows.csv");
    let options = options_for(iqleb_core::OutputFormat::Csv);
    iqleb_core::convert(&path, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(&output).unwrap().lines().count(),
        1_000_001
    );
}

#[test]
fn names_that_only_look_internal_stay_listed() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_from(
        dir.path(),
        "internal.sqlite",
        "CREATE TABLE sqliteXdata (x);
         CREATE TABLE sqlite1 (x);
         CREATE TABLE sqlite (x);
         CREATE TABLE seq (id INTEGER PRIMARY KEY AUTOINCREMENT, v);
         PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master VALUES ('table', 'sqlite_hidden', 'sqlite_hidden', 0,
             'CREATE TABLE sqlite_hidden (x)');",
    );
    assert_eq!(
        sheet_names(&path).unwrap(),
        vec!["sqliteXdata", "sqlite1", "sqlite", "seq"]
    );
}

#[test]
fn shadow_tables_are_the_ones_the_engine_reports() {
    let dir = tempfile::tempdir().unwrap();
    let scripts = [
        "CREATE VIRTUAL TABLE Docs USING FTS5(body);
         CREATE VIRTUAL TABLE bare USING fts5(body, content='');
         CREATE TABLE docs_notes (x);
         CREATE TABLE docs__data (x);
         CREATE TABLE docs_data_extra (x);
         CREATE TABLE docsdata (x);
         CREATE TABLE bare_content2 (x);
         CREATE VIRTUAL TABLE bare_content USING rtree(id, lo, hi);",
        "CREATE VIRTUAL TABLE a3 USING fts3(body);
         CREATE VIRTUAL TABLE a4 USING fts4(body, notindexed=body);
         CREATE VIRTUAL TABLE aux USING fts4aux(a4);
         CREATE TABLE a3_extra (x);
         CREATE TABLE a4_stat_2 (x);
         CREATE TABLE aux_data (x);",
        "CREATE VIRTUAL TABLE Spans USING Rtree(id, lo, hi);
         CREATE VIRTUAL TABLE wide USING rtree_i32(id, lo, hi);
         CREATE TABLE spans_node_2 (x);
         CREATE TABLE spans_notes (x);
         CREATE TABLE wide_parentx (x);",
        "CREATE VIRTUAL TABLE \"a b_c\" USING fts5(body);
         CREATE VIRTUAL TABLE \"x using y\" USING fts5(body);
         CREATE VIRTUAL TABLE [br_acket] USING fts5(body);
         CREATE VIRTUAL TABLE `tick` USING fts5(body);
         CREATE VIRTUAL TABLE 'single' USING fts5(body);
         CREATE VIRTUAL TABLE \"q\"\"uote\" USING fts5(body);
         CREATE VIRTUAL TABLE v /* c */ USING -- c
             fts5(body);
         CREATE VIRTUAL TABLE with_under USING fts5(body);
         CREATE VIRTUAL TABLE docs2 USING fts5(body);
         create virtual table lower_using using fts5(body);
         CREATE VIRTUAL TABLE quoted_mod USING \"fts5\"(body);
         CREATE VIRTUAL TABLE d$ USING fts5(body);
         CREATE VIRTUAL TABLE caf\u{e9} USING fts5(body);
         CREATE TABLE \"a b_c_more\" (x);
         CREATE TABLE single_x (x);",
        "CREATE TABLE t (x);
         PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master VALUES ('table', 'v', 'v', 0,
             'CREATE VIRTUAL TABLE v USING fts5(a)');
         INSERT INTO sqlite_master VALUES ('table', 'v_DATA', 'v_DATA', 0,
             'CREATE TABLE v_DATA (x)');
         INSERT INTO sqlite_master VALUES ('table', 'V_idx', 'V_idx', 0,
             'CREATE TABLE V_idx (x)');
         INSERT INTO sqlite_master VALUES ('table', 'v_other', 'v_other', 0,
             'CREATE TABLE v_other (x)');",
        "CREATE TABLE plainer_data (x);
         CREATE VIRTUAL TABLE plain USING fts5(body);
         CREATE TABLE plain_other (x);
         PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master VALUES ('table', 'ghost', 'ghost', 0,
             'CREATE VIRTUAL TABLE ghost USING nosuchmodule()');
         INSERT INTO sqlite_master VALUES ('table', 'ghost_data', 'ghost_data', 0,
             'CREATE TABLE ghost_data (x)');",
    ];
    for (index, script) in scripts.iter().enumerate() {
        let path = database_from(dir.path(), &format!("shadows-{index}.sqlite"), script);
        let mut listed = sheet_names(&path).unwrap();
        listed.sort();
        assert_eq!(listed, names_from_the_engine(&path), "script {index}");
    }
}

const EVERY_SUFFIX: [&str; 14] = [
    "config", "content", "data", "docsize", "idx", "node", "parent", "rowid", "segdir", "segments",
    "stat", "docid", "vocab", "foreign",
];

#[test]
fn every_suffix_hides_or_lists_as_the_engine_says_for_every_module() {
    let dir = tempfile::tempdir().unwrap();
    let virtuals = [
        "CREATE VIRTUAL TABLE v USING fts3(body)",
        "CREATE VIRTUAL TABLE v USING fts4(body)",
        "CREATE VIRTUAL TABLE v USING fts5(body)",
        "CREATE VIRTUAL TABLE v USING rtree(id, lo, hi)",
        "CREATE VIRTUAL TABLE v USING rtree_i32(id, lo, hi)",
        "CREATE VIRTUAL TABLE base USING fts5(body);
         CREATE VIRTUAL TABLE v USING fts5vocab(base, 'row')",
        "CREATE VIRTUAL TABLE base USING fts4(body);
         CREATE VIRTUAL TABLE v USING fts4aux(base)",
    ];
    for (index, create) in virtuals.iter().enumerate() {
        let mut script = format!("{create};");
        for suffix in EVERY_SUFFIX {
            script.push_str(&format!("CREATE TABLE IF NOT EXISTS v_{suffix} (x);"));
        }
        let path = database_from(dir.path(), &format!("suffixes-{index}.sqlite"), &script);
        let mut listed = sheet_names(&path).unwrap();
        listed.sort();
        assert_eq!(listed, names_from_the_engine(&path), "{create}");
    }
}

#[test]
fn a_user_table_named_like_a_geopoly_shadow_is_listed() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_from(
        dir.path(),
        "geopoly.sqlite",
        "CREATE TABLE t (x);
         PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master VALUES ('table', 'geo', 'geo', 0,
             'CREATE VIRTUAL TABLE geo USING geopoly(a)');
         INSERT INTO sqlite_master VALUES ('table', 'geo_rowid', 'geo_rowid', 0,
             'CREATE TABLE geo_rowid (x)');
         INSERT INTO sqlite_master VALUES ('table', 'geo_node', 'geo_node', 0,
             'CREATE TABLE geo_node (x)');",
    );
    assert_eq!(
        sheet_names(&path).unwrap(),
        vec!["t", "geo_rowid", "geo_node"]
    );
}

#[test]
fn a_header_with_extra_blanks_still_names_its_module() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_from(
        dir.path(),
        "blanks.sqlite",
        "CREATE TABLE t (x);
         PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master VALUES ('table', 'v', 'v', 0,
             'CREATE  VIRTUAL' || char(9) || 'TABLE /* c */ v USING fts5(a)');
         INSERT INTO sqlite_master VALUES ('table', 'v_data', 'v_data', 0,
             'CREATE TABLE v_data (x)');
         INSERT INTO sqlite_master VALUES ('table', 'v_other', 'v_other', 0,
             'CREATE TABLE v_other (x)');",
    );
    assert_eq!(sheet_names(&path).unwrap(), vec!["t", "v", "v_other"]);
}

#[test]
fn a_module_written_with_a_doubled_quote_is_not_read_as_the_module_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_from(
        dir.path(),
        "quoted-module.sqlite",
        "CREATE TABLE t (x);
         PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master VALUES ('table', 'v', 'v', 0,
             'CREATE VIRTUAL TABLE v USING \"fts\"\"5\"(a)');
         INSERT INTO sqlite_master VALUES ('table', 'v_data', 'v_data', 0,
             'CREATE TABLE v_data (x)');",
    );
    assert_eq!(sheet_names(&path).unwrap(), vec!["t", "v_data"]);
}

#[test]
fn a_header_with_if_not_exists_still_names_its_module() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_from(
        dir.path(),
        "ifnot.sqlite",
        "CREATE TABLE t (x);
         PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master VALUES ('table', 'v', 'v', 0,
             'CREATE VIRTUAL TABLE IF  NOT EXISTS v USING fts5(a)');
         INSERT INTO sqlite_master VALUES ('table', 'v_data', 'v_data', 0,
             'CREATE TABLE v_data (x)');
         INSERT INTO sqlite_master VALUES ('table', 'if', 'if', 0,
             'CREATE VIRTUAL TABLE \"if\" USING fts5(a)');
         INSERT INTO sqlite_master VALUES ('table', 'if_idx', 'if_idx', 0,
             'CREATE TABLE if_idx (x)');",
    );
    assert_eq!(sheet_names(&path).unwrap(), vec!["t", "v", "if"]);
}

#[test]
fn views_among_the_tables_count_toward_the_object_limit() {
    let dir = tempfile::tempdir().unwrap();
    for count in [375, 3_000] {
        let path = database_with_schema_objects(dir.path(), Shape::Mixed, count);
        assert_eq!(listed(&path).unwrap().len(), count / 2 + 1);
    }
    let at_limit = database_with_schema_objects(dir.path(), Shape::Mixed, OBJECT_LIMIT);
    assert_eq!(listed(&at_limit).unwrap().len(), OBJECT_LIMIT / 2 + 1);
}

const EDGE_UNITS: usize = OBJECT_LIMIT * 4;

fn edge_database(dir: &Path, name: &str, real: &str, real_units: usize) -> PathBuf {
    forge(
        dir,
        name,
        &format!("CREATE TABLE t (a, b); INSERT INTO t VALUES (1, 2); BEGIN; {real}; COMMIT;"),
        (0..(EDGE_UNITS - real_units) / 4 - 1).map(|i| plain_table(format!("x{i}"))),
    )
}

fn repeated(count: usize, template: &str) -> String {
    (0..count)
        .map(|i| template.replace("{i}", &i.to_string()))
        .collect::<Vec<_>>()
        .join(";")
}

fn assert_edge(
    dir: &Path,
    name: &str,
    real: &str,
    past_real: &str,
    real_units: usize,
    expected: usize,
) {
    let at_edge = edge_database(dir, &format!("{name}-edge.sqlite"), real, real_units);
    assert_eq!(listed(&at_edge).unwrap().len(), expected, "{name}");
    let past = edge_database(dir, &format!("{name}-past.sqlite"), past_real, real_units);
    let message = refusal(&past);
    assert!(
        message.contains("counts as 60,001 schema objects"),
        "{name}: {message}"
    );
}

#[test]
fn an_index_counts_as_three_objects() {
    let dir = tempfile::tempdir().unwrap();
    let real = repeated(500, "CREATE INDEX i{i} ON t (a)");
    let past = format!("{real};CREATE TABLE bump (a)");
    assert_edge(dir.path(), "indexes", &real, &past, 500 * 12, 58_500);
}

#[test]
fn a_virtual_table_and_its_shadow_tables_count_as_six_objects() {
    let dir = tempfile::tempdir().unwrap();
    let real = repeated(200, "CREATE VIRTUAL TABLE r{i} USING rtree(id, lo, hi)");
    let past = format!("{real};CREATE TABLE bump (a)");
    assert_edge(dir.path(), "rtrees", &real, &past, 200 * 24, 59_000);
}

#[test]
fn an_implicit_index_counts_as_a_quarter_of_an_object() {
    let dir = tempfile::tempdir().unwrap();
    let real = repeated(1_000, "CREATE TABLE u{i} (a PRIMARY KEY, b UNIQUE)");
    let past = real.replacen("b UNIQUE)", "b UNIQUE, c UNIQUE)", 1);
    assert_edge(dir.path(), "autoindexes", &real, &past, 1_000 * 6, 59_500);
}

#[test]
fn a_table_named_like_an_implicit_index_still_counts_as_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = forge(
        dir.path(),
        "lookalike.sqlite",
        "CREATE TABLE t (a, b)",
        (0..OBJECT_LIMIT).map(|i| {
            plain_table(if i < 2 {
                format!("sqlite_autoindex_x{i}")
            } else {
                format!("x{i}")
            })
        }),
    );
    let message = refusal(&path);
    assert!(
        message.contains("counts as 60,000 schema objects") || message.contains("counts as 60,001"),
        "{message}"
    );
}

#[test]
fn an_index_named_like_an_implicit_one_still_counts_as_an_index() {
    let dir = tempfile::tempdir().unwrap();
    let real = repeated(500, "CREATE INDEX sqliteXautoindex_{i} ON t (a)");
    let past = format!("{real};CREATE TABLE bump (a)");
    assert_edge(dir.path(), "indexlookalike", &real, &past, 500 * 12, 58_500);
}

const UNIQUE_COLUMNS: usize = 9;
const UNIQUE_HEAVY_ROWS: usize = 149_992;
const UNIQUE_HEAVY_TABLES: usize = (UNIQUE_HEAVY_ROWS - 2) / (UNIQUE_COLUMNS + 1);

fn unique_heavy_database(
    dir: &Path,
    name: &str,
    views: usize,
    index_prefix: &str,
    tables: usize,
) -> PathBuf {
    let columns: Vec<String> = (0..UNIQUE_COLUMNS)
        .map(|c| format!("c{c} {}", if c == 0 { "PRIMARY KEY" } else { "UNIQUE" }))
        .collect();
    let mut rows: Vec<Row> = Vec::new();
    for i in 0..tables {
        let table = format!("w{i}");
        let sql = format!("CREATE TABLE {table} ({})", columns.join(", "));
        rows.push(("table", table.clone(), table.clone(), 2, Some(sql)));
        for k in 0..UNIQUE_COLUMNS {
            let index = format!("{index_prefix}{table}_{}", k + 1);
            let sql = (!index_prefix.eq_ignore_ascii_case("sqlite_autoindex_"))
                .then(|| format!("CREATE INDEX \"{index}\" ON {table} (c{k})"));
            rows.push(("index", index, table.clone(), 3 + k as i64, sql));
        }
    }
    rows.extend((0..views).map(|i| {
        let sql = format!("CREATE VIEW v{i} AS SELECT * FROM t");
        unrooted("view", format!("v{i}"), sql)
    }));
    forge(
        dir,
        name,
        "CREATE TABLE t (a, b); CREATE TABLE pad (x); \
         INSERT INTO pad VALUES (zeroblob(60000));",
        rows,
    )
}

#[test]
fn a_schema_of_exactly_the_row_limit_is_listed_and_one_row_past_it_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let at_limit = unique_heavy_database(
        dir.path(),
        "rows-edge.sqlite",
        ROW_LIMIT - UNIQUE_HEAVY_ROWS,
        "sqlite_autoindex_",
        UNIQUE_HEAVY_TABLES,
    );
    assert_eq!(listed(&at_limit).unwrap().len(), 14_999 + 2);
    let past = unique_heavy_database(
        dir.path(),
        "rows-past.sqlite",
        ROW_LIMIT - UNIQUE_HEAVY_ROWS + 1,
        "sqlite_autoindex_",
        UNIQUE_HEAVY_TABLES,
    );
    let message = refusal(&past);
    assert!(
        message.contains("its schema has more than 150,000 entries"),
        "{message}"
    );
}

fn padded_virtual_database(dir: &Path, name: &str, count: usize) -> PathBuf {
    let pad = "p".repeat(80);
    let headers = [
        "CREATE VIRTUAL TABLE".to_string(),
        "create virtual table".to_string(),
        "CREATE\n\tVIRTUAL \r\n  TABLE".to_string(),
        format!("CREATE /* {pad} */ VIRTUAL TABLE"),
        format!("CREATE -- {pad}\nVIRTUAL TABLE"),
        format!("CREATE{}VIRTUAL TABLE", " ".repeat(80)),
        format!("CREATE VIRTUAL TABLE{}IF NOT EXISTS", " ".repeat(80)),
    ];
    forge(
        dir,
        name,
        "CREATE TABLE t (a, b)",
        (0..count).map(|i| {
            let sql = format!("{} x{i} USING fts5(a)", headers[i % headers.len()]);
            unrooted("table", format!("x{i}"), sql)
        }),
    )
}

#[test]
fn a_virtual_table_counts_as_three_objects_however_its_statement_is_padded() {
    let dir = tempfile::tempdir().unwrap();
    let at_limit = padded_virtual_database(dir.path(), "padded-edge.sqlite", 19_999);
    assert_eq!(listed(&at_limit).unwrap().len(), 20_000);
    let past = padded_virtual_database(dir.path(), "padded-past.sqlite", 20_000);
    let message = refusal(&past);
    assert!(
        message.contains("counts as 60,001 schema objects"),
        "{message}"
    );
}

#[test]
fn the_implicit_index_prefix_is_matched_without_regard_to_case() {
    let dir = tempfile::tempdir().unwrap();
    let path = unique_heavy_database(
        dir.path(),
        "upper.sqlite",
        0,
        "SQLITE_AUTOINDEX_",
        UNIQUE_HEAVY_TABLES,
    );
    assert_eq!(listed(&path).unwrap().len(), 14_999 + 2);
}

#[test]
fn an_index_whose_name_only_starts_like_the_implicit_prefix_counts_as_an_index() {
    let dir = tempfile::tempdir().unwrap();
    let path = unique_heavy_database(dir.path(), "near.sqlite", 0, "sqlite_autoindexX", 2_200);
    let message = refusal(&path);
    assert!(
        message.contains("counts as 61,602 schema objects"),
        "{message}"
    );
}

#[test]
fn the_time_limit_on_loading_a_schema_is_the_callers_to_set() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_with_schema_objects(dir.path(), Shape::Tables, 2_000);
    let error = table_names_within(&path, Duration::ZERO).unwrap_err();
    assert!(
        error.to_string().contains("takes more than 0 seconds"),
        "{error}"
    );
    assert_eq!(listed(&path).unwrap().len(), 2_000);
}
