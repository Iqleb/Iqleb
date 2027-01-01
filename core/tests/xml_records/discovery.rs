use iqleb_core::{sheets, OutputFormat};

use super::support::{convert_record, fixture, refusal};

#[test]
fn a_root_whose_children_are_one_element_needs_no_record_name() {
    let (_, report) = convert_record(&fixture("catalog.xml"), OutputFormat::Csv, None).unwrap();
    assert_eq!(report.rows, 2);
}

#[test]
fn record_elements_are_listed_as_tables() {
    let names: Vec<String> = sheets(&fixture("rss.xml"))
        .unwrap()
        .into_iter()
        .map(|sheet| sheet.name)
        .collect();
    assert_eq!(names, ["channel", "item", "guid"]);
}

#[test]
fn mixed_root_children_refuse_and_list_what_was_found() {
    let message = refusal("two_kinds.xml", None);
    assert!(message.contains("--record"), "{message}");
    assert!(
        message.contains("person") && message.contains("place"),
        "{message}"
    );
}

#[test]
fn a_record_name_that_matches_nothing_refuses_with_what_was_found() {
    let message = refusal("rss.xml", Some("entry"));
    assert!(message.contains("no 'entry' record element"), "{message}");
    assert!(
        message.contains("channel") && message.contains("item"),
        "{message}"
    );
}
