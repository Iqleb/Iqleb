use serde_json::{json, Value};

use super::*;

pub(super) fn desktop_json(name: &str, contents: &str) -> (Value, u64) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(name);
    std::fs::write(&path, contents).expect("write input");
    let inspection = iqleb_core::inspect(&path, None).expect("inspect");
    let value = serde_json::to_value(DesktopInspection::new(
        &path,
        inspection,
        &CsvOptions::default(),
    ))
    .expect("json");
    (value, contents.len() as u64)
}

#[test]
fn the_desktop_inspection_flattens_the_engine_inspection_and_adds_its_file_size() {
    let (value, bytes) = desktop_json(
        "api.json",
        r#"{"meta": null, "data": [{"id": 1}, {"id": 2}]}"#,
    );

    assert_eq!(value["format"], "json");
    assert_eq!(value["rowCount"], 2);
    assert_eq!(value["columns"][0]["arrowType"], "Int64");
    assert_eq!(value["fileBytes"], bytes);
    assert_eq!(value["notes"].as_array().unwrap().len(), 1);
    assert_eq!(
        value["noteDetails"],
        json!([{ "kind": "jsonWrapper", "key": "data", "columns": [], "count": null }])
    );
    assert_eq!(value["previewBlocks"], json!([]));
}

#[test]
fn a_document_inspection_lifts_its_preview_blocks_to_the_top_level() {
    let (value, _) = desktop_json("notes.md", "# Title\n\n- item\n");

    assert_eq!(
        value["previewBlocks"],
        json!([
            { "kind": "heading", "level": 1, "page": null, "text": "Title" },
            { "kind": "listItem", "level": 1, "page": null, "text": "item" },
        ])
    );
    assert!(value["document"].get("previewBlocks").is_none());
    assert_eq!(
        value["noteDetails"],
        json!([{ "kind": "documentScope", "key": null, "columns": [], "count": null }])
    );
}

#[test]
fn file_sizes_reports_each_regular_file_and_null_for_anything_else() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("data.csv");
    std::fs::write(&file, "a\n1\n").expect("write input");
    let paths = [
        file,
        dir.path().to_path_buf(),
        dir.path().join("missing.csv"),
    ]
    .iter()
    .map(|path| path.display().to_string())
    .collect();

    let sizes = tauri::async_runtime::block_on(file_sizes(paths)).expect("sizes");

    assert_eq!(sizes, [Some(4), None, None]);
}

#[test]
fn image_thumbnail_refuses_a_file_outside_the_image_family() {
    let dir = tempfile::tempdir().expect("temp dir");
    let csv = dir.path().join("data.csv");
    std::fs::write(&csv, "a\n1\n").expect("write input");

    let result = tauri::async_runtime::block_on(image_thumbnail(csv.display().to_string(), None));

    assert!(matches!(result, Err(error) if error.kind == "unsupported-conversion"));
}

fn workbook(dir: &tempfile::TempDir, sheets: &[(&str, bool, &[&str])]) -> std::path::PathBuf {
    let mut book = rust_xlsxwriter::Workbook::new();
    for (name, hidden, cells) in sheets {
        let sheet = book.add_worksheet().set_name(*name).expect("name");
        if *hidden {
            sheet.set_hidden(true);
        }
        for (row, cell) in cells.iter().enumerate() {
            sheet.write_string(row as u32, 0, *cell).expect("cell");
        }
    }
    let path = dir.path().join("book.xlsx");
    book.save(&path).expect("save");
    path
}

fn opened(path: &Path, selector: Option<&SheetSelector>) -> Result<Value, IqlebError> {
    open_inspection(path, selector, &CsvOptions::default())
        .map(|inspection| serde_json::to_value(inspection).expect("json"))
}

#[test]
fn an_empty_first_sheet_opens_on_the_first_sheet_with_data_and_names_the_skipped_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = workbook(
        &dir,
        &[
            ("Cover", false, &[]),
            ("Notes", false, &[]),
            ("Data", false, &["a", "1"]),
            ("More", false, &["b", "2"]),
        ],
    );

    let value = opened(&path, None).expect("opens");

    assert_eq!(value["inspectedSheet"], "Data");
    assert_eq!(
        value["sheetNames"],
        json!(["Cover", "Notes", "Data", "More"])
    );
    assert_eq!(value["skippedEmptySheet"], "Cover");
}

#[test]
fn a_hidden_empty_sheet_is_not_a_candidate_before_a_visible_one_with_data() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = workbook(
        &dir,
        &[
            ("Cover", false, &[]),
            ("Lookup", true, &["x", "1"]),
            ("Data", false, &["a", "1"]),
        ],
    );

    let value = opened(&path, None).expect("opens");

    assert_eq!(value["inspectedSheet"], "Data");
    assert_eq!(value["skippedEmptySheet"], "Cover");
}

#[test]
fn a_first_sheet_with_data_is_opened_without_a_skip_note() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = workbook(
        &dir,
        &[("Data", false, &["a", "1"]), ("Other", false, &["b", "2"])],
    );

    let value = opened(&path, None).expect("opens");

    assert_eq!(value["inspectedSheet"], "Data");
    assert!(value["skippedEmptySheet"].is_null());
}

#[test]
fn a_workbook_whose_sheets_are_all_empty_is_still_refused() {
    for names in [&["One", "Two"][..], &["Only"]] {
        let dir = tempfile::tempdir().expect("temp dir");
        let sheets: Vec<(&str, bool, &[&str])> =
            names.iter().map(|name| (*name, false, &[][..])).collect();
        let path = workbook(&dir, &sheets);

        let error = opened(&path, None).expect_err("refused");

        assert!(
            matches!(error, IqlebError::EmptyInput { .. }),
            "{names:?}: {error}"
        );
    }
}

#[test]
fn a_sheet_named_on_purpose_that_is_empty_is_still_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = workbook(&dir, &[("Cover", false, &[]), ("Data", false, &["a", "1"])]);

    let error = opened(&path, Some(&SheetSelector::Name("Cover".into()))).expect_err("refused");

    assert!(matches!(error, IqlebError::EmptyInput { .. }), "{error}");
}

#[test]
fn the_sheet_with_data_is_found_after_hundreds_of_empty_sheets() {
    let dir = tempfile::tempdir().expect("temp dir");
    let names: Vec<String> = (0..300).map(|i| format!("Blank{i}")).collect();
    let mut sheets: Vec<(&str, bool, &[&str])> = names
        .iter()
        .map(|name| (name.as_str(), false, &[][..]))
        .collect();
    sheets.push(("Last", false, &["a", "1"]));
    let path = workbook(&dir, &sheets);

    let value = opened(&path, None).expect("opens");

    assert_eq!(value["inspectedSheet"], "Last");
    assert_eq!(value["skippedEmptySheet"], "Blank0");
}

#[test]
fn a_rewritten_workbook_is_read_afresh_after_an_earlier_open_of_the_same_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = workbook(&dir, &[("Cover", false, &[]), ("Data", false, &["a", "1"])]);
    assert_eq!(
        opened(&path, None).expect("opens")["inspectedSheet"],
        "Data"
    );

    workbook(
        &dir,
        &[("Cover", false, &[]), ("Other", false, &["b", "2"])],
    );

    assert_eq!(
        opened(&path, None).expect("opens")["inspectedSheet"],
        "Other"
    );
}

#[test]
fn concurrent_opens_of_the_same_path_each_find_the_sheet_with_data() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = workbook(&dir, &[("Cover", false, &[]), ("Data", false, &["a", "1"])]);

    let found: Vec<Value> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| opened(&path, None).expect("opens")))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("joins"))
            .collect()
    });

    assert!(found.iter().all(|v| v["inspectedSheet"] == "Data"));
}

fn workbook_of_sheets(
    dir: &tempfile::TempDir,
    build: impl Fn(usize) -> Option<Vec<&'static str>>,
    count: usize,
) -> std::path::PathBuf {
    let mut book = rust_xlsxwriter::Workbook::new();
    for index in 0..count {
        let sheet = book
            .add_worksheet()
            .set_name(format!("S{index}"))
            .expect("name");
        for (column, cell) in build(index).unwrap_or_default().iter().enumerate() {
            sheet.write_string(0, column as u16, *cell).expect("cell");
        }
    }
    let path = dir.path().join("many.xlsx");
    book.save(&path).expect("save");
    path
}

#[test]
fn at_most_sixteen_candidates_are_inspected_in_full_before_the_refusal_stands() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = workbook_of_sheets(&dir, |index| (index > 0).then(|| vec!["dup", "dup"]), 60);
    ATTEMPTS.with(|attempts| attempts.set(0));

    let error = opened(&path, None).expect_err("refused");

    assert!(matches!(error, IqlebError::EmptyInput { .. }), "{error}");
    assert_eq!(ATTEMPTS.with(std::cell::Cell::get), MAX_SHEETS_TRIED);
}

#[test]
fn the_workbook_parts_are_parsed_once_for_the_whole_scan() {
    let _guard = crate::commands::FD_HEAVY_TESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().expect("temp dir");
    let path = workbook_of_sheets(&dir, |index| (index == 399).then(|| vec!["a", "b"]), 400);
    let before = iqleb_core::workbook_part_reads();

    let value = opened(&path, None).expect("opens");

    assert_eq!(value["inspectedSheet"], "S399");
    assert!(iqleb_core::workbook_part_reads() - before <= 3);
}

fn bmp_header(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"BM".to_vec();
    bytes.extend(54u32.to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(54u32.to_le_bytes());
    bytes.extend(40u32.to_le_bytes());
    bytes.extend(width.to_le_bytes());
    bytes.extend(height.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(24u16.to_le_bytes());
    bytes.extend([0; 24]);
    bytes
}

#[test]
fn icon_fits_reports_each_picture_and_null_for_anything_else() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a.bmp"), bmp_header(256, 256)).expect("write");
    std::fs::write(dir.path().join("b.bmp"), bmp_header(300, 300)).expect("write");
    std::fs::write(dir.path().join("c.csv"), "a\n1\n").expect("write input");
    let paths = ["a.bmp", "b.bmp", "c.csv"]
        .iter()
        .map(|name| dir.path().join(name).display().to_string())
        .collect();

    let found = tauri::async_runtime::block_on(icon_fits(paths)).expect("fits");

    let flags: Vec<_> = found
        .iter()
        .map(|fit| fit.map(|f| (f.width, f.ico, f.icns)))
        .collect();
    assert_eq!(
        flags,
        [Some((256, true, true)), Some((300, false, false)), None]
    );
}

#[test]
fn a_collection_inspection_reports_its_member_count_and_describes_the_first_member() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("family.ttc");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/fixtures/fonts/mixed.ttc"
        ),
        &path,
    )
    .expect("copy collection");
    let inspection = open_inspection(&path, None, &CsvOptions::default()).expect("inspect");
    let value = serde_json::to_value(inspection).expect("json");
    assert_eq!(value["format"], "ttc");
    assert_eq!(value["family"], "font");
    assert_eq!(value["font"]["members"], 3);
    assert_eq!(value["font"]["outlines"], "TrueType");
}

#[test]
fn a_single_font_inspection_carries_no_member_count() {
    let inspection = iqleb_core::inspect(
        std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/fixtures/fonts/latin.ttf"
        )),
        None,
    )
    .expect("inspect");
    let value = serde_json::to_value(inspection).expect("json");
    assert!(value["font"].get("members").is_none(), "{value}");
}
