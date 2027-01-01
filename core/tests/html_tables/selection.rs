use iqleb_core::{sheets, OutputFormat};

use super::support::{convert_table, csv_of, refusal, staged, staged_fixture};

#[test]
fn the_default_is_the_first_table() {
    assert_eq!(csv_of("two_tables.html", None), "a,b\n1,2\n");
}

#[test]
fn a_table_is_chosen_by_name_or_zero_based_index() {
    assert_eq!(csv_of("two_tables.html", Some("table-2")), "x\n9\n");
    assert_eq!(csv_of("two_tables.html", Some("1")), "x\n9\n");
}

#[test]
fn the_tables_are_listed_for_fan_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged_fixture(dir.path(), "two_tables.html");
    let names: Vec<(String, bool)> = sheets(&input)
        .unwrap()
        .into_iter()
        .map(|sheet| (sheet.name, sheet.hidden))
        .collect();
    assert_eq!(
        names,
        [("table-1".to_owned(), false), ("table-2".to_owned(), false)]
    );
}

#[test]
fn a_table_that_matches_nothing_lists_the_tables_found() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged_fixture(dir.path(), "two_tables.html");
    let message = refusal(&input, Some("prices"));
    assert!(message.contains("no table 'prices'"), "{message}");
    assert!(
        message.contains("table-1") && message.contains("table-2"),
        "{message}"
    );
}

#[test]
fn an_index_past_the_end_is_refused_with_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged_fixture(dir.path(), "two_tables.html");
    let message = refusal(&input, Some("5"));
    assert!(message.contains("out of range; it holds 2"), "{message}");
}

#[test]
fn a_page_of_four_tables_names_the_first_and_last_table_and_no_other_command() {
    let dir = tempfile::tempdir().unwrap();
    let page = "<table><tr><th>a</th></tr><tr><td>1</td></tr></table>".repeat(4);
    let input = staged(dir.path(), "four.html", page.as_bytes());
    let message = refusal(&input, Some("prices"));
    assert!(
        message.ends_with("it has no table 'prices'. It holds: table-1 to table-4"),
        "{message}"
    );
    assert!(convert_table(&input, OutputFormat::Csv, Some("table-4")).is_ok());
}

#[test]
fn a_page_of_three_tables_names_each_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let page = "<table><tr><th>a</th></tr><tr><td>1</td></tr></table>".repeat(3);
    let input = staged(dir.path(), "three.html", page.as_bytes());
    let message = refusal(&input, Some("prices"));
    assert!(
        message.ends_with("it has no table 'prices'. It holds: table-1, table-2, table-3"),
        "{message}"
    );
}

#[test]
fn the_report_of_a_plain_table_names_only_its_size_and_the_tables_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged_fixture(dir.path(), "two_tables.html");
    let (_, report) = convert_table(&input, OutputFormat::Csv, None).unwrap();
    let text = report.notes.join("\n");
    assert!(
        text.starts_with("HTML tables: 'table-1' read as 1 rows with 2 columns"),
        "{text}"
    );
    assert!(!text.contains(" 0 "), "{text}");
    assert!(text.contains("1 other table was not converted"), "{text}");
}
