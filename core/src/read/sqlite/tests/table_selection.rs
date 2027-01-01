use super::support::*;
use super::*;

#[test]
fn identifiers_are_quoted_and_embedded_quotes_doubled() {
    assert_eq!(quote_ident("users"), "\"users\"");
    assert_eq!(quote_ident("odd name"), "\"odd name\"");
    assert_eq!(
        quote_ident("a\"; drop table x --"),
        "\"a\"\"; drop table x --\""
    );
}

#[test]
fn a_named_table_is_resolved_exactly_then_case_insensitively() {
    let names = vec!["users".to_string(), "Orders".to_string()];
    let by_name = |n: &str| {
        resolve_table(&names, Some(&SheetSelector::Name(n.to_string()))).map_err(|e| e.kind())
    };
    assert_eq!(by_name("users").unwrap(), "users");
    assert_eq!(by_name("Orders").unwrap(), "Orders");
    assert_eq!(by_name("USERS").unwrap(), "users");
    assert_eq!(by_name("orders").unwrap(), "Orders");
    assert_eq!(by_name("missing"), Err("table-not-found"));
}

#[test]
fn index_and_fan_out_selectors_resolve_like_a_workbooks_sheets() {
    let names = vec!["users".to_string(), "orders".to_string()];
    assert_eq!(
        resolve_table(&names, Some(&SheetSelector::Index(1))).unwrap(),
        "orders"
    );
    assert_eq!(
        resolve_table(&names, Some(&SheetSelector::All)).unwrap(),
        "users"
    );
    assert_eq!(resolve_table(&names, None).unwrap(), "users");
    assert_eq!(
        resolve_table(&names, Some(&SheetSelector::Index(9)))
            .unwrap_err()
            .kind(),
        "table-index-out-of-range"
    );
    assert_eq!(
        resolve_table(&[], None).unwrap_err().kind(),
        "table-index-out-of-range"
    );
}

#[test]
fn an_all_digit_value_selects_the_table_with_that_name_before_the_index() {
    let names: Vec<String> = ["2", "0", "1", "2024"].map(String::from).into();
    let by_index = |i: usize| resolve_table(&names, Some(&SheetSelector::Index(i))).unwrap();
    assert_eq!(by_index(0), "0");
    assert_eq!(by_index(1), "1");
    assert_eq!(by_index(2), "2");
    assert_eq!(by_index(2024), "2024");
    let plain: Vec<String> = ["users", "orders"].map(String::from).into();
    assert_eq!(
        resolve_table(&plain, Some(&SheetSelector::Index(1))).unwrap(),
        "orders"
    );
    assert_eq!(
        resolve_table(&plain, Some(&SheetSelector::Index(9)))
            .unwrap_err()
            .kind(),
        "table-index-out-of-range"
    );
}

#[test]
fn an_all_tables_run_lists_the_schema_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.sqlite");
    let conn = Connection::open(&path).unwrap();
    let names: Vec<String> = (0..40).map(|i| format!("t{i}")).collect();
    for name in &names {
        conn.execute_batch(&format!(
            "CREATE TABLE {name} (x); INSERT INTO {name} VALUES (1);"
        ))
        .unwrap();
    }
    drop(conn);
    let _shared = share_sqlite(std::slice::from_ref(&path));
    let cancellation = ConversionCancellation::new();
    for name in &names {
        let selector = SheetSelector::Name(name.clone());
        let source = open(&path, Some(&selector), false, &cancellation).unwrap();
        assert_eq!(source.batches.map(Result::unwrap).count(), 1);
    }
    assert_eq!(schema_listings(&path), 1);
}

#[test]
fn a_module_is_named_after_any_blank() {
    for blank in [" ", "\n", " \u{feff}"] {
        let sql = format!("CREATE{blank}VIRTUAL{blank}TABLE t USING fts5(a)");
        assert_eq!(module_of(&sql).as_deref(), Some("fts5"), "{sql:?}");
    }
}
