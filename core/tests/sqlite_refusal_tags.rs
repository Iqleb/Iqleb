use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};
use rusqlite::Connection;

#[test]
fn naming_a_view_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("views.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE t (x); CREATE VIEW totals AS SELECT 1 AS n")
        .unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Json,
        sheet: Some(SheetSelector::Name("totals".into())),
        ..Default::default()
    };
    let error = convert(&path, &dir.path().join("o.json"), &options, |_| {}).unwrap_err();
    let tag = error
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value);
    assert_eq!(tag.as_deref(), Some("sqlite-refused"), "{error}");
}
