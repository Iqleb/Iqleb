use crate::common::dirs::names as files_in;
use crate::common::inspect;
use crate::common::sqlite::{jsonl_rows, write_db, PEOPLE};
use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

const TWO_TABLES: &str = "
    CREATE TABLE users (id INTEGER, name TEXT);
    INSERT INTO users VALUES (1, 'Amina');
    CREATE TABLE orders (id INTEGER, total REAL);
    INSERT INTO orders VALUES (10, 9.99);
    INSERT INTO orders VALUES (11, 4.50);
";

#[test]
fn tables_are_listed_in_declaration_order_and_the_first_is_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "shop.sqlite", TWO_TABLES);

    let info = inspect(&db);
    assert_eq!(info.sheet_names, vec!["users", "orders"]);
    assert_eq!(info.row_count, Some(1));
    assert_eq!(
        iqleb_core::sheet_names(&db).unwrap(),
        vec!["users", "orders"]
    );
}

#[test]
fn a_table_is_selected_by_name_or_by_index() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "shop.sqlite", TWO_TABLES);

    for selector in [
        SheetSelector::Name("orders".to_string()),
        SheetSelector::Name("ORDERS".to_string()),
        SheetSelector::Index(1),
    ] {
        let info = iqleb_core::inspect(&db, Some(&selector)).expect("inspect the chosen table");
        assert_eq!(info.row_count, Some(2), "{selector:?}");
        assert_eq!(
            crate::common::schema_of(&info),
            vec![
                ("id".to_string(), "integer".to_string()),
                ("total".to_string(), "float".to_string()),
            ],
            "{selector:?}"
        );
    }
}

#[test]
fn an_unknown_table_names_the_ones_that_exist() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "shop.sqlite", TWO_TABLES);

    let err = iqleb_core::inspect(&db, Some(&SheetSelector::Name("customers".to_string())))
        .expect_err("no such table");
    assert_eq!(err.kind(), "table-not-found");
    assert_eq!(
        err.to_string(),
        "Table 'customers' not found. This database contains: users, orders."
    );

    let err = iqleb_core::inspect(&db, Some(&SheetSelector::Index(7))).expect_err("no such index");
    assert_eq!(err.kind(), "table-index-out-of-range");
    assert!(
        err.to_string().contains("this database has 2 tables"),
        "{err}"
    );
}

#[test]
fn every_table_converts_to_its_own_file() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "shop.sqlite", TWO_TABLES);

    for name in iqleb_core::sheet_names(&db).unwrap() {
        let output = iqleb_core::sheet_output_path(&db, &name, OutputFormat::Csv);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            sheet: Some(SheetSelector::Name(name.clone())),
            ..Default::default()
        };
        let report = convert(&db, &output, &options, |_| {}).expect("convert one table");
        assert_eq!(report.rows, if name == "users" { 1 } else { 2 }, "{name}");
        assert!(output.exists(), "{}", output.display());
    }

    let users = std::fs::read_to_string(dir.path().join("shop-users.csv")).unwrap();
    assert_eq!(users, "id,name\n1,Amina\n");
    let orders = std::fs::read_to_string(dir.path().join("shop-orders.csv")).unwrap();
    assert_eq!(orders, "id,total\n10,9.99\n11,4.5\n");
}

#[test]
fn internal_tables_and_views_are_not_offered() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "shop.sqlite",
        "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT);
         INSERT INTO users (name) VALUES ('Amina');
         CREATE VIEW named AS SELECT name FROM users;",
    );

    assert_eq!(inspect(&db).sheet_names, vec!["users"]);
}

#[test]
fn full_text_index_storage_is_not_offered_as_tables() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "fts.sqlite",
        "CREATE VIRTUAL TABLE docs USING fts5(title, body);
         INSERT INTO docs VALUES ('hello', 'world');
         CREATE TABLE plain (x);
         INSERT INTO plain VALUES (1);
         CREATE TABLE docs_tags (tag TEXT PRIMARY KEY, uses INTEGER) WITHOUT ROWID;
         INSERT INTO docs_tags VALUES ('greeting', 2);",
    );

    assert_eq!(inspect(&db).sheet_names, vec!["docs", "plain", "docs_tags"]);
    let err = iqleb_core::inspect(&db, Some(&SheetSelector::Name("docs_data".to_string())))
        .expect_err("index storage is not a table");
    assert_eq!(
        err.to_string(),
        "Table 'docs_data' not found. This database contains: docs, plain, docs_tags."
    );

    for name in iqleb_core::sheet_names(&db).unwrap() {
        let output = iqleb_core::sheet_output_path(&db, &name, OutputFormat::Csv);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            sheet: Some(SheetSelector::Name(name)),
            ..Default::default()
        };
        convert(&db, &output, &options, |_| {}).expect("convert one table");
    }
    assert_eq!(
        files_in(dir.path()),
        vec![
            "fts-docs.csv",
            "fts-docs_tags.csv",
            "fts-plain.csv",
            "fts.sqlite"
        ]
    );
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(read("fts-docs.csv"), "title,body\nhello,world\n");
    assert_eq!(read("fts-plain.csv"), "x\n1\n");
    assert_eq!(read("fts-docs_tags.csv"), "tag,uses\ngreeting,2\n");
}

#[test]
fn spatial_index_storage_is_not_offered_as_tables() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "rtree.sqlite",
        "CREATE VIRTUAL TABLE spans USING rtree(id, low, high);
         INSERT INTO spans VALUES (1, 0.5, 1.5);",
    );

    assert_eq!(inspect(&db).sheet_names, vec!["spans"]);
    assert_eq!(
        jsonl_rows(&db),
        vec![serde_json::json!({"id": 1, "low": 0.5, "high": 1.5})]
    );
}

fn write_db_with_unavailable_module_first(dir: &Path) -> PathBuf {
    let path = dir.join("vec_first.sqlite");
    let conn = Connection::open(&path).expect("create test database");
    conn.execute_batch(
        "PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master (type, name, tbl_name, rootpage, sql)
         VALUES ('table', 'SpatialIndex', 'SpatialIndex', 0,
                 'CREATE VIRTUAL TABLE SpatialIndex USING VirtualSpatialIndex()');",
    )
    .expect("register unavailable virtual table");
    conn.close().expect("close test database");
    let conn = Connection::open(&path).expect("reopen test database");
    conn.execute_batch(PEOPLE).expect("populate test database");
    conn.close().expect("close test database");
    path
}

#[test]
fn a_virtual_table_whose_module_is_missing_is_not_offered() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db_with_unavailable_module_first(dir.path());

    assert_eq!(iqleb_core::sheet_names(&db).unwrap(), vec!["people"]);
    assert_eq!(inspect(&db).row_count, Some(2));
    assert_eq!(jsonl_rows(&db).len(), 2);
}

#[test]
fn selecting_a_virtual_table_whose_module_is_missing_names_the_module() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db_with_unavailable_module_first(dir.path());

    let err = iqleb_core::inspect(&db, Some(&SheetSelector::Name("SpatialIndex".to_string())))
        .expect_err("module is not built in");
    let message = err.to_string();
    assert!(message.contains("'SpatialIndex'"), "{message}");
    assert!(message.contains("VirtualSpatialIndex"), "{message}");
}

#[test]
fn table_and_column_names_that_look_like_sql_are_read_literally() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "odd.sqlite",
        r#"CREATE TABLE "we""ird" ("a""b" INTEGER, "select" TEXT);
           INSERT INTO "we""ird" VALUES (1, 'x');"#,
    );

    let info = inspect(&db);
    assert_eq!(info.sheet_names, vec![r#"we"ird"#]);
    assert_eq!(
        crate::common::schema_of(&info),
        vec![
            (r#"a"b"#.to_string(), "integer".to_string()),
            ("select".to_string(), "string".to_string()),
        ]
    );
    assert_eq!(info.row_count, Some(1));
}

#[test]
fn generated_columns_remain_visible() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "generated.sqlite",
        "CREATE TABLE measurements (
             value INTEGER,
             doubled INTEGER GENERATED ALWAYS AS (value * 2) STORED,
             tripled INTEGER GENERATED ALWAYS AS (value * 3) VIRTUAL
         );
         INSERT INTO measurements (value) VALUES (21);",
    );

    assert_eq!(
        crate::common::schema_of(&inspect(&db)),
        vec![
            ("value".to_string(), "integer".to_string()),
            ("doubled".to_string(), "integer".to_string()),
            ("tripled".to_string(), "integer".to_string()),
        ]
    );
    assert_eq!(
        jsonl_rows(&db),
        vec![serde_json::json!({"value": 21, "doubled": 42, "tripled": 63})]
    );
}

#[test]
fn virtual_table_hidden_columns_are_not_exposed() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "search.sqlite",
        "CREATE VIRTUAL TABLE documents USING fts5(body);
         INSERT INTO documents (body) VALUES ('searchable text');",
    );

    assert_eq!(
        crate::common::schema_of(&inspect(&db)),
        vec![("body".to_string(), "string".to_string())]
    );
    assert_eq!(
        jsonl_rows(&db),
        vec![serde_json::json!({"body": "searchable text"})]
    );
}

#[test]
fn an_invalid_utf8_column_name_is_rejected_instead_of_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "invalid-column.sqlite",
        r#"CREATE TABLE data ("fuzz_column" TEXT);
           INSERT INTO data VALUES ('value');"#,
    );

    let mut bytes = std::fs::read(&db).expect("read database bytes");
    let needle = b"fuzz_column";
    let offsets: Vec<usize> = bytes
        .windows(needle.len())
        .enumerate()
        .filter_map(|(offset, window)| (window == needle).then_some(offset))
        .collect();
    assert_eq!(
        offsets.len(),
        1,
        "column name must have one schema occurrence"
    );
    bytes[offsets[0]] = 0xff;
    std::fs::write(&db, bytes).expect("write hostile database bytes");

    let err = iqleb_core::inspect(&db, None).expect_err("invalid UTF-8 column name");
    assert_eq!(err.kind(), "invalid-data");
    assert!(err.to_string().ends_with("it is probably damaged"), "{err}");
    assert!(err.to_string().contains(&db.display().to_string()));
    match &err {
        iqleb_core::IqlebError::InvalidData { path, .. } => {
            assert_eq!(path, &db.display().to_string());
        }
        other => panic!("expected InvalidData, got {other:?}"),
    }
}

#[test]
fn a_table_wider_than_probe_chunk_still_resolves_generated_columns() {
    const COLS: usize = 520;
    let dir = tempfile::tempdir().unwrap();

    let declared = (0..COLS).map(|i| format!("c{i:04}")).collect::<Vec<_>>();
    let mut sql = String::from("CREATE TABLE wide (\n");
    for name in &declared {
        sql.push_str(&format!("{name} INTEGER,\n"));
    }
    sql.push_str(
        "doubled INTEGER GENERATED ALWAYS AS (c0000 * 2) STORED,\n\
         tripled INTEGER GENERATED ALWAYS AS (c0000 * 3) VIRTUAL\n);\n",
    );
    let values = (0..COLS).map(|i| (i + 1).to_string()).collect::<Vec<_>>();
    sql.push_str(&format!(
        "INSERT INTO wide ({}) VALUES ({});\n",
        declared.join(", "),
        values.join(", ")
    ));
    let db = write_db(dir.path(), "wide-generated.sqlite", &sql);

    let schema = crate::common::schema_of(&inspect(&db));
    assert_eq!(
        schema.len(),
        COLS + 2,
        "every declared column plus both generated ones"
    );
    assert!(schema.iter().all(|(_, ty)| ty == "integer"));

    let rows = jsonl_rows(&db);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["c0000"], serde_json::json!(1));
    assert_eq!(rows[0]["doubled"], serde_json::json!(2));
    assert_eq!(rows[0]["tripled"], serde_json::json!(3));
}

#[test]
fn a_database_with_only_views_says_it_has_no_tables() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "views_only.db",
        "CREATE VIEW v AS SELECT 1 AS id;",
    );
    let err = iqleb_core::inspect(&db, None).expect_err("no tables");
    assert_eq!(err.kind(), "empty-input");
    assert!(err.to_string().contains("views aren't converted"), "{err}");
}

const DIGIT_NAMES: [&str; 8] = ["03", "007", "+1", "-1", " 1", "1 ", "3", "plain"];

#[test]
fn a_value_that_is_exactly_a_table_name_selects_that_table() {
    let dir = tempfile::tempdir().unwrap();
    let sql: String = DIGIT_NAMES
        .iter()
        .map(|name| format!("CREATE TABLE \"{name}\"(v); INSERT INTO \"{name}\" VALUES('{name}');"))
        .collect();
    let db = write_db(dir.path(), "digits.sqlite", &sql);

    for name in DIGIT_NAMES {
        let selector = name.parse::<SheetSelector>().unwrap();
        let info = iqleb_core::inspect(&db, Some(&selector)).expect("inspect the named table");
        assert_eq!(info.inspected_sheet.as_deref(), Some(name), "{name:?}");
    }
}

#[test]
fn a_digit_value_that_is_not_a_table_name_stays_an_index() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "digits.sqlite",
        "CREATE TABLE \"03\"(v); CREATE TABLE b(v); CREATE TABLE c(v); CREATE TABLE d(v);",
    );

    let by_index = iqleb_core::inspect(&db, Some(&"3".parse().unwrap())).unwrap();
    assert_eq!(by_index.inspected_sheet.as_deref(), Some("d"));
    let by_padded = iqleb_core::inspect(&db, Some(&"003".parse().unwrap())).unwrap();
    assert_eq!(by_padded.inspected_sheet.as_deref(), Some("d"));
    let err = iqleb_core::inspect(&db, Some(&"07".parse().unwrap())).expect_err("no such table");
    assert_eq!(err.kind(), "table-index-out-of-range");
}

fn assert_wide_table_reads(columns: usize) {
    let dir = tempfile::tempdir().unwrap();
    let declared = (0..columns).map(|i| format!("c{i:04}")).collect::<Vec<_>>();
    let types = ["INTEGER", "TEXT", "REAL"];
    let definitions = declared
        .iter()
        .enumerate()
        .map(|(i, name)| format!("{name} {}", types[i % 3]))
        .collect::<Vec<_>>();
    let mut sql = format!("CREATE TABLE wide ({});\n", definitions.join(", "));
    for row in 0..3usize {
        let values = (0..columns)
            .map(|i| match (i % 3, row) {
                (_, 2) if i % 5 == 0 => "NULL".to_string(),
                (0, _) => (i * 10 + row).to_string(),
                (1, _) => format!("'t{i}r{row}'"),
                _ => format!("{}.5", i + row),
            })
            .collect::<Vec<_>>();
        sql.push_str(&format!(
            "INSERT INTO wide VALUES ({});\n",
            values.join(", ")
        ));
    }
    let db = write_db(dir.path(), "wide.sqlite", &sql);

    let schema = crate::common::schema_of(&inspect(&db));
    assert_eq!(schema.len(), columns);
    for (i, (name, ty)) in schema.iter().enumerate() {
        assert_eq!(name, &declared[i]);
        assert_eq!(ty, ["integer", "string", "float"][i % 3], "{name}");
    }

    let rows = jsonl_rows(&db);
    assert_eq!(rows.len(), 3);
    for (row, record) in rows.iter().enumerate() {
        for (i, name) in declared.iter().enumerate() {
            let expected = match (i % 3, row) {
                (_, 2) if i % 5 == 0 => serde_json::Value::Null,
                (0, _) => serde_json::json!(i * 10 + row),
                (1, _) => serde_json::json!(format!("t{i}r{row}")),
                _ => serde_json::json!((i + row) as f64 + 0.5),
            };
            assert_eq!(record[name], expected, "row {row} column {name}");
        }
    }
}

#[test]
fn a_401_column_table_reads_every_cell() {
    assert_wide_table_reads(401);
}

#[test]
fn a_500_column_table_reads_every_cell() {
    assert_wide_table_reads(500);
}

#[test]
fn a_1001_column_table_reads_every_cell() {
    assert_wide_table_reads(1001);
}

#[test]
fn a_table_at_the_sqlite_column_limit_reads_every_cell() {
    assert_wide_table_reads(2000);
}

fn late_text_db(dir: &Path, rows: u32, text_row: u32, extra_columns: u32) -> PathBuf {
    let extra: String = (0..extra_columns).map(|i| format!(", c{i}")).collect();
    let copies: String = (0..extra_columns).map(|_| ", i").collect();
    write_db(
        dir,
        "late.sqlite",
        &format!(
            "CREATE TABLE t(v{extra});
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {rows})
             INSERT INTO t SELECT CASE WHEN i = {text_row} THEN 'late' ELSE i END{copies} FROM n;"
        ),
    )
}

fn first_column(info: &iqleb_core::Inspection) -> (String, Option<u64>) {
    (crate::common::schema_of(info)[0].1.clone(), info.row_count)
}

#[test]
fn inspect_takes_the_types_of_a_large_table_from_its_first_8192_rows() {
    let dir = tempfile::tempdir().unwrap();
    let db = late_text_db(dir.path(), 8200, 8193, 0);

    assert_eq!(first_column(&inspect(&db)), ("integer".to_string(), None));
    assert_eq!(
        jsonl_rows(&db)[0]["v"],
        serde_json::Value::String("1".to_string())
    );
}

#[test]
fn inspect_takes_the_types_of_a_wide_large_table_from_its_first_8192_rows() {
    let dir = tempfile::tempdir().unwrap();
    let db = late_text_db(dir.path(), 8200, 8193, 400);

    assert_eq!(first_column(&inspect(&db)), ("integer".to_string(), None));
}

#[test]
fn inspect_counts_a_table_of_exactly_8192_rows_and_reads_all_of_its_types() {
    let dir = tempfile::tempdir().unwrap();
    let db = late_text_db(dir.path(), 8192, 8192, 0);

    assert_eq!(
        first_column(&inspect(&db)),
        ("string".to_string(), Some(8192))
    );
}

#[test]
fn inspect_stops_counting_at_the_first_row_past_8192() {
    let dir = tempfile::tempdir().unwrap();
    let db = late_text_db(dir.path(), 8193, 1, 0);

    assert_eq!(first_column(&inspect(&db)), ("string".to_string(), None));
}

#[test]
fn a_virtual_generated_column_may_call_a_math_function() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "math.sqlite",
        "CREATE TABLE shapes(id INTEGER PRIMARY KEY, area REAL, side REAL GENERATED ALWAYS AS (sqrt(area)) VIRTUAL,
             cube REAL GENERATED ALWAYS AS (power(side, 3) + ceil(0.5)) VIRTUAL);
         INSERT INTO shapes(area) VALUES (4.0), (9.0);
         CREATE TABLE shapes_stored(id INTEGER PRIMARY KEY, area REAL, side REAL GENERATED ALWAYS AS (sqrt(area)) STORED);
         INSERT INTO shapes_stored(area) VALUES (4.0), (9.0);",
    );

    let rows = jsonl_rows(&db);
    assert_eq!(rows[0]["side"], 2.0);
    assert_eq!(rows[1]["side"], 3.0);
    assert_eq!(rows[1]["cube"], 28.0);
    assert_eq!(
        Connection::open(&db)
            .unwrap()
            .query_row("SELECT sqrt(4.0)", [], |row| row.get::<_, f64>(0))
            .unwrap(),
        2.0
    );
}
