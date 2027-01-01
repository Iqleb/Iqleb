use std::sync::atomic::{AtomicUsize, Ordering};

use iqleb_core::{ConversionCancellation, OutputFormat};

use super::*;
use crate::inputs::plan_sheet_outputs;

const BOOK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../data/test_datasets/sample/excel/customers_sample.xlsx"
);

fn convert_book(
    sheets: usize,
    cancel_after: Option<usize>,
) -> (Vec<serde_json::Value>, Vec<String>) {
    let dir = tempfile::tempdir().expect("temp dir");
    let book = dir.path().join("book.xlsx");
    std::fs::copy(BOOK, &book).expect("copy workbook");
    let sheet = iqleb_core::sheet_names(&book)
        .expect("sheet names")
        .remove(0);
    let names = vec![sheet; sheets];
    let planned: Vec<_> = plan_sheet_outputs(&book, &names, OutputFormat::Csv)
        .expect("plan outputs")
        .into_iter()
        .enumerate()
        .map(|(index, (sheet, output))| (index, sheet, output))
        .collect();
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    if cancel_after == Some(0) {
        cancellation.cancel();
    }
    let finished = AtomicUsize::new(0);
    let sink = BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|_| {
            if Some(finished.fetch_add(1, Ordering::SeqCst) + 1) == cancel_after {
                cancellation.cancel();
            }
        },
    };
    let template = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    let outcomes = convert_planned(&book, &planned, 1, &template, &sink)
        .iter()
        .map(|outcome| serde_json::to_value(outcome).expect("serialize outcome"))
        .collect();
    drop(planned);
    let mut files: Vec<String> = std::fs::read_dir(dir.path())
        .expect("list directory")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    files.sort();
    (outcomes, files)
}

#[test]
fn a_run_cancelled_before_it_starts_converts_no_sheet_and_writes_no_file() {
    let (outcomes, files) = convert_book(3, Some(0));
    assert_eq!(outcomes.len(), 3);
    for outcome in &outcomes {
        assert_eq!(outcome["ok"], false, "{outcome}");
        assert_eq!(outcome["error"]["kind"], "cancelled", "{outcome}");
        assert_eq!(outcome["error"]["fields"]["stage"], "queue", "{outcome}");
    }
    assert_eq!(files, ["book.xlsx"]);
}

#[test]
fn cancelling_after_one_sheet_keeps_its_output_and_cancels_the_rest() {
    let (outcomes, files) = convert_book(3, Some(1));
    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
    for outcome in &outcomes[1..] {
        assert_eq!(outcome["error"]["kind"], "cancelled", "{outcome}");
    }
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files.contains(&"book.xlsx".to_owned()));
}

#[test]
fn an_uncancelled_run_converts_every_sheet() {
    let (outcomes, files) = convert_book(3, None);
    assert!(outcomes.iter().all(|outcome| outcome["ok"] == true));
    assert_eq!(files.len(), 4, "{files:?}");
}

#[test]
fn custom_delimited_output_reaches_every_sheet() {
    let dir = tempfile::tempdir().expect("temp dir");
    let book = dir.path().join("book.xlsx");
    std::fs::copy(BOOK, &book).expect("copy workbook");
    let sheet = iqleb_core::sheet_names(&book)
        .expect("sheet names")
        .remove(0);
    let planned: Vec<_> = plan_sheet_outputs(&book, &[sheet], OutputFormat::DelimitedText)
        .expect("plan outputs")
        .into_iter()
        .enumerate()
        .map(|(index, (sheet, output))| (index, sheet, output))
        .collect();
    let delimited = DelimitedOutputArgs {
        delimiter: Some(";".into()),
        header: Some(false),
        line_ending: Some("crlf".into()),
    }
    .into_options()
    .expect("delimited options");
    let template = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited,
        ..ConvertOptions::default()
    };
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    let sink = BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|_| {},
    };
    let outcomes = convert_planned(&book, &planned, 1, &template, &sink);
    for outcome in &outcomes {
        let value = serde_json::to_value(outcome).expect("serialize outcome");
        assert_eq!(value["ok"], true, "{value}");
    }
    drop(planned);
    let written = std::fs::read_dir(dir.path())
        .expect("list directory")
        .map(|entry| entry.expect("entry").path())
        .find(|path| path.file_name().is_some_and(|n| n != "book.xlsx"))
        .expect("sheet output");
    let text = std::fs::read_to_string(written).expect("read output");
    let first_line = text.split("\r\n").next().expect("line");
    assert!(
        first_line.contains(';') && !first_line.contains(','),
        "{text}"
    );
    assert_eq!(
        text.matches('\n').count(),
        text.matches("\r\n").count(),
        "{text}"
    );
}

fn convert_default_workbook(data_in_first: bool) -> (Vec<serde_json::Value>, Vec<String>) {
    let dir = tempfile::tempdir().expect("temp dir");
    let book = dir.path().join("book.xlsx");
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let first = workbook
        .add_worksheet()
        .set_name("Sheet1")
        .expect("name sheet");
    if data_in_first {
        first.write_string(0, 0, "id").expect("write header");
        first.write_number(1, 0, 1.0).expect("write cell");
    }
    workbook
        .add_worksheet()
        .set_name("Sheet2")
        .expect("name sheet");
    workbook
        .add_worksheet()
        .set_name("Sheet3")
        .expect("name sheet");
    workbook.save(&book).expect("save workbook");
    let names = iqleb_core::sheet_names(&book).expect("sheet names");
    let planned: Vec<_> = plan_sheet_outputs(&book, &names, OutputFormat::Csv)
        .expect("plan outputs")
        .into_iter()
        .enumerate()
        .map(|(index, (sheet, output))| (index, sheet, output))
        .collect();
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    let sink = BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|_| {},
    };
    let template = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    let outcomes = convert_planned(&book, &planned, 1, &template, &sink)
        .iter()
        .map(|outcome| serde_json::to_value(outcome).expect("serialize outcome"))
        .collect();
    drop(planned);
    let mut files: Vec<String> = std::fs::read_dir(dir.path())
        .expect("list directory")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    files.sort();
    (outcomes, files)
}

#[test]
fn blank_sheets_are_skipped_when_another_sheet_converts() {
    let (outcomes, files) = convert_default_workbook(true);
    assert_eq!(outcomes.len(), 3);
    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
    for outcome in &outcomes[1..] {
        assert_eq!(outcome["ok"], false, "{outcome}");
        assert_eq!(outcome["skipped"], true, "{outcome}");
        assert_eq!(outcome["error"]["kind"], "empty-input", "{outcome}");
        assert_eq!(
            outcome["error"]["fields"]["detailTag"], "sheet-is-empty",
            "{outcome}"
        );
    }
    assert_eq!(files.len(), 2, "{files:?}");
}

#[test]
fn a_workbook_whose_sheets_are_all_blank_still_fails() {
    let (outcomes, files) = convert_default_workbook(false);
    assert_eq!(outcomes.len(), 3);
    for outcome in &outcomes {
        assert_eq!(outcome["ok"], false, "{outcome}");
        assert!(outcome.get("skipped").is_none(), "{outcome}");
        assert_eq!(outcome["error"]["kind"], "empty-input", "{outcome}");
    }
    assert_eq!(files, ["book.xlsx"]);
}

#[cfg(target_os = "linux")]
fn open_handles(path: &Path) -> usize {
    let target = std::fs::canonicalize(path).expect("canonical path");
    std::fs::read_dir("/proc/self/fd")
        .expect("list fds")
        .filter_map(|entry| std::fs::read_link(entry.ok()?.path()).ok())
        .filter(|link| *link == target)
        .count()
}

#[cfg(target_os = "linux")]
fn handles_held_between_sheets(sheets: usize) -> (usize, usize) {
    let dir = tempfile::tempdir().expect("temp dir");
    let book = dir.path().join("book.xlsx");
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for index in 0..sheets {
        let sheet = workbook
            .add_worksheet()
            .set_name(format!("S{index}"))
            .expect("name sheet");
        sheet.write_number(0, 0, 1.0).expect("write cell");
    }
    workbook.save(&book).expect("save workbook");
    let names = iqleb_core::sheet_names(&book).expect("sheet names");
    let planned: Vec<_> = plan_sheet_outputs(&book, &names, OutputFormat::Csv)
        .expect("plan outputs")
        .into_iter()
        .enumerate()
        .map(|(index, (sheet, output))| (index, sheet, output))
        .collect();
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    let held = AtomicUsize::new(0);
    let sink = BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|_| {
            held.fetch_max(open_handles(&book), Ordering::SeqCst);
        },
    };
    let template = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    let outcomes = convert_planned(&book, &planned, 1, &template, &sink);
    assert!(outcomes.iter().all(BatchFileOutcome::converted));
    (held.into_inner(), open_handles(&book))
}

#[cfg(target_os = "linux")]
#[test]
fn a_run_of_two_sheets_or_more_keeps_one_archive_open_and_releases_it_at_the_end() {
    for sheets in [2, 63, 64] {
        let (held, after) = handles_held_between_sheets(sheets);
        assert_eq!((held, after), (1, 0), "{sheets}");
    }
}

fn workbook_of(sheets: usize) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let book = dir.path().join("book.xlsx");
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for index in 0..sheets {
        workbook
            .add_worksheet()
            .set_name(format!("S{index}"))
            .expect("name sheet");
    }
    workbook.save(&book).expect("save workbook");
    (dir, book)
}

#[test]
fn a_workbook_over_the_ceiling_is_refused_before_any_reservation() {
    let _guard = crate::commands::FD_HEAVY_TESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (dir, book) = workbook_of(10_001);
    let error = plan_sheets(&book, OutputFormat::Csv, &Default::default())
        .map(|planned| planned.len())
        .expect_err("refused");
    assert_eq!(error.kind, "fanout-over-ceiling");
    assert_eq!(error.fields["count"], "10001");
    assert_eq!(error.fields["ceiling"], "10000");
    assert_eq!(error.fields["unit"], "sheet");
    let files: Vec<_> = std::fs::read_dir(dir.path()).expect("list").collect();
    assert_eq!(files.len(), 1);
}

#[test]
fn a_workbook_at_the_ceiling_is_planned_in_full() {
    let _guard = crate::commands::FD_HEAVY_TESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (_dir, book) = workbook_of(10_000);
    let planned = plan_sheets(&book, OutputFormat::Csv, &Default::default()).expect("planned");
    assert_eq!(planned.len(), 10_000);
}

const DATABASE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/fuzz/corpus/sqlite_read/quoted_identifiers"
);

fn sqlite_run_shares_during(tables: usize) -> Vec<bool> {
    let dir = tempfile::tempdir().expect("temp dir");
    let database = dir.path().join("many.sqlite");
    std::fs::copy(DATABASE, &database).expect("copy database");
    let table = iqleb_core::sheet_names(&database)
        .expect("table names")
        .remove(0);
    let names = vec![table; tables];
    let planned: Vec<_> = plan_sheet_outputs(&database, &names, OutputFormat::Csv)
        .expect("plan outputs")
        .into_iter()
        .enumerate()
        .map(|(index, (sheet, output))| (index, sheet, output))
        .collect();
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    let seen = std::sync::Mutex::new(Vec::new());
    let sink = BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|_| {
            seen.lock()
                .unwrap()
                .push(iqleb_core::sqlite_is_shared(&database))
        },
    };
    let template = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    convert_planned(&database, &planned, 1, &template, &sink);
    assert!(!iqleb_core::sqlite_is_shared(&database));
    seen.into_inner().unwrap()
}

#[test]
fn a_wide_sqlite_all_tables_run_shares_the_database_until_it_ends() {
    let seen = sqlite_run_shares_during(SHARED_ARCHIVE_MIN_PARTS);
    assert_eq!(seen.len(), SHARED_ARCHIVE_MIN_PARTS);
    assert!(seen.iter().all(|shared| *shared));
}

#[test]
fn a_narrow_sqlite_all_tables_run_shares_nothing() {
    let seen = sqlite_run_shares_during(SHARED_ARCHIVE_MIN_PARTS - 1);
    assert!(seen.iter().all(|shared| !*shared));
}

#[test]
fn a_legacy_workbook_all_sheets_run_loads_the_workbook_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let book = dir.path().join("book.xls");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/fixtures/hidden-sheets/hidden_first.xls"
        ),
        &book,
    )
    .expect("copy workbook");
    let names = iqleb_core::sheet_names(&book).expect("sheet names");
    let planned: Vec<_> = plan_sheet_outputs(&book, &names, OutputFormat::Csv)
        .expect("plan outputs")
        .into_iter()
        .enumerate()
        .map(|(index, (sheet, output))| (index, sheet, output))
        .collect();
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    let sink = BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|_| {},
    };
    let template = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    convert_planned(&book, &planned, 1, &template, &sink);
    assert_eq!(iqleb_core::workbook_loads(&book), Some(1));
}

#[test]
fn planning_the_sheets_of_a_folder_named_like_a_workbook_is_refused_as_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("x.xlsx");
    std::fs::create_dir(&path).expect("create folder");

    let error = plan_sheets(&path, OutputFormat::Csv, &Default::default())
        .map(drop)
        .expect_err("folder");

    crate::inputs::folder_tests::assert_folder_refusal(&error, &path);
}

fn plan_fixture(name: &str) -> (tempfile::TempDir, PathBuf, AppError) {
    let dir = tempfile::tempdir().expect("temp dir");
    let book = dir.path().join(name);
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/fixtures/non-cell-sheets/"
        )
        .to_string()
            + name,
        &book,
    )
    .expect("copy workbook");
    let error = plan_sheets(&book, OutputFormat::Csv, &Default::default())
        .expect_err("no cell sheet to plan");
    (dir, book, error)
}

#[test]
fn a_workbook_of_only_non_cell_sheets_is_refused_with_the_cli_detail() {
    for name in [
        "chart_only.xlsx",
        "dialog_only.xlsx",
        "macro_only.xlsx",
        "mixed.xlsx",
        "many_charts.xlsx",
        "long_name.xlsx",
    ] {
        let (_dir, book, error) = plan_fixture(name);
        let sheets = iqleb_core::sheets(&book).expect("sheets");
        let expected = AppError::from(
            iqleb_core::no_cell_sheets_error(&book, &sheets).expect("no cell sheets"),
        );
        assert_eq!(error.kind, "empty-input", "{name}");
        assert_eq!(error.message, expected.message, "{name}");
        assert_eq!(error.fields, expected.fields, "{name}");
        assert_eq!(error.fields["detailTag"], "no-sheet-holds-cells", "{name}");
        assert!(error.fields.contains_key("sheets"), "{name}");
    }
}

#[test]
fn a_workbook_that_lists_no_sheets_is_refused_with_the_cli_wording() {
    let (_dir, book, error) = plan_fixture("no_sheets.xlsx");
    assert_eq!(error.kind, "empty-input");
    assert_eq!(
        error.message,
        format!("'{}' has no sheets.", book.display())
    );
}

#[test]
fn an_empty_list_names_tables_for_a_database_and_sheets_for_a_workbook() {
    let database = ensure_has_sheets(Path::new("a.db"), 0).unwrap_err();
    assert_eq!(database.message, "'a.db' has no tables.");
    let workbook = ensure_has_sheets(Path::new("a.xlsx"), 0).unwrap_err();
    assert_eq!(workbook.message, "'a.xlsx' has no sheets.");
    assert!(ensure_has_sheets(Path::new("a.xlsx"), 1).is_ok());
}

#[test]
fn every_table_of_a_page_is_planned_beside_it_and_errors_name_the_page() {
    let dir = tempfile::tempdir().expect("temp dir");
    let page = dir.path().join("page.html");
    let table = "<table><tr><th>a</th></tr><tr><td>1</td></tr></table>";
    std::fs::write(&page, table.repeat(2)).expect("write page");
    let saving = Saving::default();
    let planned = plan_sheets(&page, OutputFormat::Csv, &saving).expect("plan tables");
    let outputs: Vec<_> = planned
        .iter()
        .map(|(_, table, output)| {
            (
                table.as_str(),
                output
                    .as_ref()
                    .expect("a reserved output")
                    .path()
                    .to_path_buf(),
            )
        })
        .collect();
    assert_eq!(
        outputs,
        [
            ("table-1", dir.path().join("page-table-1.csv")),
            ("table-2", dir.path().join("page-table-2.csv")),
        ]
    );
    let reading = Reading::for_target(&page, OutputFormat::Csv).expect("read page");
    let sink = BatchSink {
        known: &KnownOutputs::default(),
        cancellation: &ConversionCancellation::new(),
        emit: &|_| {},
    };
    let template = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    let run = |planned: &[(usize, String, Reservation)]| {
        convert_planned(reading.path(), planned, 1, &template, &sink)
            .into_iter()
            .map(|outcome| serde_json::to_string(&outcome.naming_input(&reading)).unwrap())
            .collect::<Vec<_>>()
    };
    let converted = run(&planned);
    assert!(converted
        .iter()
        .all(|outcome| outcome.contains("\"ok\":true")));
    drop(planned);
    let written = std::fs::read_to_string(dir.path().join("page-table-2.csv")).unwrap();
    assert_eq!(written.trim_end().lines().collect::<Vec<_>>(), ["a", "1"]);
    let missing = saving
        .fanout(&page, &["table-9".to_owned()], OutputFormat::Csv)
        .expect("plan a missing table");
    let failed = run(&missing).remove(0);
    assert!(failed.contains("\"ok\":false"), "{failed}");
    for outcome in converted.iter().chain([&failed]) {
        assert!(!outcome.contains("html-tables\""), "{outcome}");
        assert!(!outcome.contains("iqleb-tables-"), "{outcome}");
    }
    drop(missing);
    std::fs::write(&page, "<p>text</p>").expect("write page");
    let error = plan_sheets(&page, OutputFormat::Csv, &saving).expect_err("no table");
    assert_eq!(error.fields["path"], page.display().to_string());
}
