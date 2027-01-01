use super::*;

pub(super) fn schema_listings(path: &Path) -> usize {
    let wanted = std::fs::canonicalize(path).unwrap();
    LISTINGS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|listed| std::fs::canonicalize(listed).is_ok_and(|real| real == wanted))
        .count()
}

pub(super) fn connections_opened(path: &Path) -> usize {
    OPENS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|opened| opened.ends_with(path))
        .count()
}

pub(super) fn many_tables(path: &Path, count: usize) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let names: Vec<String> = (0..count).map(|i| format!("t{i}")).collect();
    for name in &names {
        conn.execute_batch(&format!(
            "CREATE TABLE {name} (x); INSERT INTO {name} VALUES (1);"
        ))
        .unwrap();
    }
    names
}

pub(super) fn convert_table(path: &Path, name: &str) {
    let selector = SheetSelector::Name(name.to_string());
    let source = open(path, Some(&selector), false, &ConversionCancellation::new()).unwrap();
    assert_eq!(source.batches.map(Result::unwrap).count(), 1);
}
