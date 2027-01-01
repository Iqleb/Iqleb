use super::assert_refused_without_touching_the_destination;
use crate::excel_support::{
    directory_entries, hand_built_sheet, write_hand_built_workbook, write_workbook_with_extras,
};
use iqleb_core::{
    convert, convert_with_cancellation, inspect, ConversionCancellation, ConvertOptions,
    OutputFormat,
};

#[test]
fn a_cell_past_the_per_cell_xml_budget_is_refused_without_touching_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let oversized = "a".repeat(16 * 1024 * 1024 + 1);
    let sheet = hand_built_sheet(
        "",
        &format!(
            r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
               <row r="2"><c r="A2" t="str"><v>{oversized}</v></c></row>"#
        ),
    );
    let book = write_hand_built_workbook(dir.path(), "over_limit_cell", &sheet);

    assert_refused_without_touching_the_destination(&book, "read-failed");
}

#[test]
fn a_shared_string_table_past_the_index_budget_is_refused_without_touching_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let entries = 32 * 1024 * 1024 / std::mem::size_of::<u64>() + 1;
    let mut sst = String::with_capacity(entries * 5 + 128);
    sst.push_str(r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#);
    for _ in 0..entries {
        sst.push_str("<si/>");
    }
    sst.push_str("</sst>");
    let sheet = hand_built_sheet("", r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row>"#);
    let book = write_workbook_with_extras(
        dir.path(),
        "over_limit_index",
        &sheet,
        None,
        Some(&sst),
        None,
    );

    assert_refused_without_touching_the_destination(&book, "read-failed");
}

#[test]
fn a_shared_string_entry_past_its_budget_is_refused_without_touching_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let oversized = "a".repeat(16 * 1024 * 1024 + 1);
    let sst = format!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>{oversized}</t></si></sst>"#
    );
    let sheet = hand_built_sheet("", r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row>"#);
    let book = write_workbook_with_extras(
        dir.path(),
        "over_limit_entry",
        &sheet,
        None,
        Some(&sst),
        None,
    );

    assert_refused_without_touching_the_destination(&book, "read-failed");
}

#[test]
fn cancelling_a_workbook_conversion_partway_keeps_the_destination_and_the_next_one_whole() {
    const DISTINCT: usize = 12_000;
    const ROWS: usize = 7 * 8_192;
    let dir = tempfile::tempdir().unwrap();
    let mut sst =
        String::from(r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#);
    for index in 0..DISTINCT {
        sst.push_str(&format!("<si><t>word-{index}</t></si>"));
    }
    sst.push_str("</sst>");
    let mut rows =
        String::from(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>word</t></is></c></row>"#);
    let mut expected = String::from("word\n");
    for row in 0..ROWS {
        let index = row * 7 % DISTINCT;
        rows.push_str(&format!(
            r#"<row r="{}"><c t="s"><v>{index}</v></c></row>"#,
            row + 2
        ));
        expected.push_str(&format!("word-{index}\n"));
    }
    let book = write_workbook_with_extras(
        dir.path(),
        "words",
        &hand_built_sheet("", &rows),
        None,
        Some(&sst),
        None,
    );
    let output = dir.path().join("words.csv");
    std::fs::write(&output, "the destination the user already had").unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };

    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();
    let error = convert_with_cancellation(&book, &output, &options, &cancellation, move |_| {
        from_callback.cancel()
    })
    .expect_err("a cancelled conversion must not report success");
    assert_eq!(error.kind(), "cancelled");
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "the destination the user already had"
    );
    assert!(!directory_entries(dir.path())
        .iter()
        .any(|entry| entry.contains("iqleb-tmp")));

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.row_count, Some(ROWS as u64));
    assert_eq!(info.sample[1][0], Some("word-7".to_string()));

    convert(&book, &output, &options, |_| {}).unwrap();
    assert!(
        std::fs::read_to_string(&output).unwrap() == expected,
        "the conversion after a cancelled one lost or misplaced a shared string"
    );
}
