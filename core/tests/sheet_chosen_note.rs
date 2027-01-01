use crate::common::sqlite::write_db;
use iqleb_core::{
    convert, inspect, ConvertOptions, ConvertReport, IqlebError, NoteKind, OutputFormat,
};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

const TWO_TABLES: &str = "
    CREATE TABLE customers (id INTEGER);
    INSERT INTO customers VALUES (1);
    CREATE TABLE orders (id INTEGER);
    INSERT INTO orders VALUES (10);
";

fn book(dir: &Path, sheets: &[(&str, bool)]) -> PathBuf {
    let mut workbook = Workbook::new();
    for (name, filled) in sheets {
        let sheet = workbook.add_worksheet();
        sheet.set_name(*name).unwrap();
        if *filled {
            sheet.write_string(0, 0, "id").unwrap();
            sheet.write_number(1, 0, 1).unwrap();
        }
    }
    let path = dir.join("book.xlsx");
    workbook.save(&path).unwrap();
    path
}

fn converted(input: &Path, sheet: Option<&str>, to: OutputFormat) -> ConvertReport {
    let options = ConvertOptions {
        to,
        sheet: sheet.map(|name| name.parse().unwrap()),
        fail_on_loss: sheet.is_some(),
        ..ConvertOptions::default()
    };
    let output = input.with_extension("out");
    convert(input, &output, &options, |_| {}).expect("converts")
}

fn chosen(report: &ConvertReport) -> Vec<(&str, Option<u64>)> {
    report
        .notes
        .iter()
        .zip(&report.note_details)
        .filter(|(_, detail)| detail.kind == NoteKind::SheetChosen)
        .map(|(text, detail)| (text.as_str(), detail.count))
        .collect()
}

#[test]
fn a_database_converted_without_a_table_says_how_many_were_not() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_db(dir.path(), "shop.db", TWO_TABLES);
    let report = converted(&input, None, OutputFormat::Csv);
    assert_eq!(
        chosen(&report),
        [(
            "Converted the table 'customers'; 1 other table was not converted. Another table can be chosen by name (--table NAME for one of them or --table all for every table on the command line).",
            Some(1)
        )]
    );
}

#[test]
fn a_table_that_needs_a_missing_module_counts_as_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_db(
        dir.path(),
        "ghost.db",
        "CREATE TABLE a (id INTEGER);
         PRAGMA writable_schema = ON;
         INSERT INTO sqlite_master (type, name, tbl_name, rootpage, sql)
         VALUES ('table', 'ghost', 'ghost', 0, 'CREATE VIRTUAL TABLE ghost USING nosuchmod(x)');
         PRAGMA writable_schema = OFF;",
    );
    assert_eq!(
        chosen(&converted(&input, None, OutputFormat::Csv))[0].1,
        Some(1)
    );
}

#[test]
fn a_workbook_converted_without_a_sheet_says_how_many_were_not() {
    let dir = tempfile::tempdir().unwrap();
    let input = book(dir.path(), &[("Jan", true), ("Feb", true), ("Mar", true)]);
    let expected = [(
        "Converted the sheet 'Jan'; 2 other sheets were not converted. Another sheet can be chosen by name (--sheet NAME for one of them or --sheet all for every sheet on the command line).",
        Some(2),
    )];
    assert_eq!(
        chosen(&converted(&input, None, OutputFormat::Csv)),
        expected
    );
    let hidden =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hidden-sheets/hidden_first.xls");
    let legacy = dir.path().join("hidden_first.xls");
    std::fs::copy(hidden, &legacy).unwrap();
    assert_eq!(
        chosen(&converted(&legacy, None, OutputFormat::Csv))[0].1,
        Some(1)
    );
}

#[test]
fn a_choice_or_a_single_table_gives_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "shop.db", TWO_TABLES);
    let two = book(dir.path(), &[("Jan", true), ("Feb", true)]);
    for (input, name) in [(&db, "customers"), (&db, "0"), (&two, "Jan"), (&two, "1")] {
        assert!(chosen(&converted(input, Some(name), OutputFormat::Csv)).is_empty());
    }
    let one = write_db(dir.path(), "one.db", "CREATE TABLE a (id INTEGER);");
    assert!(chosen(&converted(&one, None, OutputFormat::Csv)).is_empty());
}

#[test]
fn blank_sheets_of_an_xlsx_are_not_counted() {
    let dir = tempfile::tempdir().unwrap();
    let blank = [("Sheet1", true), ("Sheet2", false), ("Sheet3", false)];
    let input = book(dir.path(), &blank);
    assert!(chosen(&converted(&input, None, OutputFormat::Csv)).is_empty());
    let mixed = [("Sheet1", true), ("Sheet2", false), ("Sheet3", true)];
    let input = book(dir.path(), &mixed);
    let report = converted(&input, None, OutputFormat::Csv);
    assert_eq!(chosen(&report)[0].1, Some(1));
}

#[test]
fn inspect_lists_the_tables_and_gives_no_such_note() {
    let dir = tempfile::tempdir().unwrap();
    for input in [
        write_db(dir.path(), "shop.db", TWO_TABLES),
        book(dir.path(), &[("Jan", true), ("Feb", true)]),
    ] {
        let info = inspect(&input, None).unwrap();
        assert_eq!(info.sheet_names.len(), 2);
        assert!(info
            .note_details
            .iter()
            .all(|detail| detail.kind != NoteKind::SheetChosen));
    }
}

#[test]
fn counting_the_sheets_left_out_reads_the_workbook_part_once_more() {
    let dir = tempfile::tempdir().unwrap();
    let input = book(
        dir.path(),
        &["A", "B", "C", "D", "E", "F", "G", "H"].map(|name| (name, name != "H")),
    );
    let reads = |sheet: Option<&str>| {
        let before = iqleb_core::workbook_part_reads();
        converted(&input, sheet, OutputFormat::Csv);
        iqleb_core::workbook_part_reads() - before
    };
    reads(Some("A"));
    assert_eq!(reads(None), reads(Some("A")) + 1);
    assert_eq!(
        chosen(&converted(&input, None, OutputFormat::Csv))[0].1,
        Some(6)
    );
}

const PLANNER: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:1\r\nDTSTART:20260101\r\nEND:VEVENT\r\nBEGIN:VTODO\r\nUID:2\r\nSUMMARY:pay rent\r\nEND:VTODO\r\nBEGIN:VJOURNAL\r\nUID:3\r\nEND:VJOURNAL\r\nEND:VCALENDAR\r\n";
const PAGE: &str = "<table><tr><th>a</th></tr><tr><td>1</td></tr></table><table><tr><th>b</th></tr><tr><td>2</td></tr></table>";

fn left_out(input: &Path, first: &str, count: u64) {
    let tables = if count == 1 {
        "table was"
    } else {
        "tables were"
    };
    let text = format!(
        "Converted the table '{first}'; {count} other {tables} not converted. Another table can be chosen by name (--table NAME for one of them or --table all for every table on the command line)."
    );
    assert_eq!(
        chosen(&converted(input, None, OutputFormat::Csv)),
        [(text.as_str(), Some(count))]
    );
    assert!(chosen(&converted(input, Some(first), OutputFormat::Csv)).is_empty());
    let info = inspect(input, None).unwrap();
    assert_eq!(info.sheet_names.len() as u64, count + 1);
    assert!(info
        .note_details
        .iter()
        .all(|detail| detail.kind != NoteKind::SheetChosen));
}

#[test]
fn a_calendar_says_how_many_component_tables_were_not_converted() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("planner.ics");
    std::fs::write(&input, PLANNER).unwrap();
    left_out(&input, "events", 2);
}

#[test]
fn an_html_page_says_how_many_tables_were_not_converted() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("page.html-tables");
    std::fs::write(&input, PAGE).unwrap();
    left_out(&input, "table-1", 1);
}

#[test]
fn a_calendar_or_page_with_one_table_gives_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let calendar = dir.path().join("one.ics");
    std::fs::write(
        &calendar,
        "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:2\r\nEND:VTODO\r\nEND:VCALENDAR\r\n",
    )
    .unwrap();
    let page = dir.path().join("one.html-tables");
    std::fs::write(&page, "<table><tr><th>a</th></tr></table>").unwrap();
    for input in [&calendar, &page] {
        assert!(chosen(&converted(input, None, OutputFormat::Csv)).is_empty());
    }
}

#[test]
fn fail_on_loss_refuses_what_was_left_out_and_writes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let calendar = dir.path().join("planner.ics");
    std::fs::write(&calendar, PLANNER).unwrap();
    let page = dir.path().join("page.html-tables");
    std::fs::write(&page, PAGE).unwrap();
    for input in [
        calendar,
        page,
        write_db(dir.path(), "shop.db", TWO_TABLES),
        book(dir.path(), &[("Jan", true), ("Feb", true)]),
    ] {
        let output = input.with_extension("out");
        let options = |sheet: Option<&str>| ConvertOptions {
            to: OutputFormat::Csv,
            sheet: sheet.map(|name| name.parse().unwrap()),
            fail_on_loss: true,
            ..ConvertOptions::default()
        };
        let error = convert(&input, &output, &options(None), |_| {}).expect_err("refused");
        assert!(matches!(error, IqlebError::FidelityLoss { .. }), "{error}");
        assert!(!output.exists());
        convert(&input, &output, &options(Some("0")), |_| {}).expect("a named table converts");
    }
}

fn refusal(input: &Path) -> IqlebError {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss: true,
        ..ConvertOptions::default()
    };
    let output = input.with_extension("refused");
    let error = convert(input, &output, &options, |_| {}).unwrap_err();
    assert!(!output.exists());
    error
}

#[test]
fn a_refusal_names_how_many_were_left_out_and_how_to_choose() {
    let dir = tempfile::tempdir().unwrap();
    let database = write_db(dir.path(), "shop.db", TWO_TABLES);
    let workbook = book(dir.path(), &[("Jan", true), ("Feb", true), ("Mar", true)]);
    for (input, advice) in [
        (&database, "1 other table would be left out. Another table can be chosen by name (--table NAME for one of them or --table all for every table on the command line)."),
        (&workbook, "2 other sheets would be left out. Another sheet can be chosen by name (--sheet NAME for one of them or --sheet all for every sheet on the command line)."),
    ] {
        let error = refusal(input);
        assert_eq!(error.kind(), "fidelity-loss");
        assert_eq!(
            error.to_string(),
            format!(
                "Refusing to write '{}': the conversion would lose fidelity (sheetChosen). Nothing was written to that path. {advice}",
                input.with_extension("refused").display()
            )
        );
    }
}

#[test]
fn an_input_with_nothing_else_to_convert_passes_fail_on_loss() {
    let dir = tempfile::tempdir().unwrap();
    for input in [
        write_db(dir.path(), "one.db", "CREATE TABLE a (id INTEGER);"),
        book(dir.path(), &[("Sheet1", true), ("Sheet2", false)]),
    ] {
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            fail_on_loss: true,
            ..ConvertOptions::default()
        };
        let output = input.with_extension("out");
        convert(&input, &output, &options, |_| {}).expect("nothing is left out");
        assert!(output.exists());
    }
}
