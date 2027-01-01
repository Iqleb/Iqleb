use super::*;

#[test]
fn a_legacy_workbook_is_loaded_once_for_every_sheet_job_of_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xls");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/fixtures/hidden-sheets/hidden_first.xls"
        ),
        &book,
    )
    .unwrap();
    convert_every_sheet(std::slice::from_ref(&book), dir.path());
    assert_eq!(iqleb_core::workbook_loads(&book), Some(1));
}

fn write_sheets(path: &Path, sheets: usize) {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for index in 1..=sheets {
        let sheet = workbook
            .add_worksheet()
            .set_name(format!("S{index}"))
            .unwrap();
        sheet.write_string(0, 0, "id").unwrap();
        sheet.write_number(1, 0, index as f64).unwrap();
    }
    workbook.save(path).unwrap();
}

fn convert_every_sheet(books: &[PathBuf], dir: &Path) {
    convert_all_sheets(
        books,
        Some(TargetFormat::Csv),
        None,
        Codec::default(),
        iqleb_core::DEFAULT_ROW_GROUP_SIZE,
        Some(1),
        false,
        CsvOptions::default(),
        DelimitedOutputOptions::default(),
        ImageOptions::default(),
        iqleb_core::PdfPageOptions::default(),
        Some(dir),
        None,
        IfExists::Refuse,
        false,
    )
    .unwrap();
}

#[test]
fn a_many_sheet_workbook_parses_its_zip_index_a_fixed_number_of_times() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xlsx");
    write_sheets(&book, 64);
    convert_every_sheet(std::slice::from_ref(&book), dir.path());
    assert!((1..16).contains(&iqleb_core::archive_parses(&book)));
}

#[test]
fn a_workbook_of_64_sheets_keeps_its_slot_behind_64_smaller_workbooks() {
    let dir = tempfile::tempdir().unwrap();
    let mut books: Vec<PathBuf> = (0..70)
        .map(|index| {
            let book = dir.path().join(format!("small{index}.xlsx"));
            write_sheets(&book, 2);
            book
        })
        .collect();
    let wide = dir.path().join("wide.xlsx");
    write_sheets(&wide, 64);
    books.push(wide.clone());
    convert_every_sheet(&books, dir.path());
    assert!((1..16).contains(&iqleb_core::archive_parses(&wide)));
}
