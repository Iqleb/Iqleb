use crate::common::ods_book::{jsonl, ods_with_body};

#[test]
fn pre_1900_date_values_read_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let rows: String = ["1883-11-18", "1899-12-29", "1899-12-30", "1899-12-31", "1900-01-01"]
        .iter()
        .map(|date| {
            format!(
                r#"<table:table-row><table:table-cell office:value-type="date" office:date-value="{date}"><text:p>{date}</text:p></table:table-cell></table:table-row>"#
            )
        })
        .collect();
    let book = ods_with_body(
        dir.path(),
        &format!(
            r#"<table:table table:name="Sheet1"><table:table-row><table:table-cell office:value-type="string"><text:p>d</text:p></table:table-cell></table:table-row>{rows}</table:table>"#
        ),
    );
    assert_eq!(
        jsonl(&book).unwrap(),
        "{\"d\":\"1883-11-18\"}\n{\"d\":\"1899-12-29\"}\n{\"d\":\"1899-12-30\"}\n{\"d\":\"1899-12-31\"}\n{\"d\":\"1900-01-01\"}\n"
    );
}
