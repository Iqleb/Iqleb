use iqleb_core::{CsvOptions, InputFormat, SheetSelector};

use super::inspect_tables;
use crate::known_inputs::KnownInputs;

const PAGE: &str = "<table><tr><th>item</th></tr><tr><td>tea</td></tr></table>\
    <table><tr><th>city</th><th>people</th></tr><tr><td>Amman</td><td>4</td></tr></table>";

fn names(selector: Option<&str>) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("page.html");
    std::fs::write(&path, PAGE).unwrap();
    let known = KnownInputs::default();
    let selector = selector.map(|name| SheetSelector::Name(name.to_owned()));
    let read = inspect_tables(&known, &path, selector.as_ref(), &CsvOptions::default()).unwrap();
    assert_eq!(read.inspection.format, InputFormat::HtmlTables);
    assert_eq!(read.inspection.sheet_names, ["table-1", "table-2"]);
    assert_eq!(read.file_bytes, Some(PAGE.len() as u64));
    read.inspection
        .columns
        .into_iter()
        .map(|column| column.name)
        .collect()
}

#[test]
fn a_page_is_read_for_the_table_that_is_chosen() {
    assert_eq!(names(None), ["item"]);
    assert_eq!(names(Some("table-2")), ["city", "people"]);
}

#[test]
fn a_page_without_a_table_is_refused_by_its_own_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("page.html");
    std::fs::write(&path, "<p>No table here</p>").unwrap();
    let error =
        inspect_tables(&KnownInputs::default(), &path, None, &CsvOptions::default()).unwrap_err();
    assert_eq!(error.fields["detailTag"], "html-tables-refused");
    assert_eq!(error.fields["path"], path.display().to_string());
    assert!(!error.message.contains(".html-tables"), "{}", error.message);
}
