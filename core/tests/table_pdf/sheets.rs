use std::path::{Path, PathBuf};

use iqleb_core::{ConvertOptions, OutputFormat, PdfOrientation, PdfPageOptions, SheetSelector};
use rust_xlsxwriter::Workbook;

use super::support::extract;

fn workbook(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut book = Workbook::new();
    for (name, rows) in [("Alpha", 3u32), ("Beta", 96), ("Gamma", 2)] {
        let sheet = book.add_worksheet().set_name(name).unwrap();
        sheet.write_string(0, 0, format!("{name}-id")).unwrap();
        sheet.write_string(0, 1, format!("{name}-value")).unwrap();
        for row in 1..=rows {
            sheet.write_number(row, 0, f64::from(row)).unwrap();
            sheet
                .write_string(row, 1, format!("{name} row {row}"))
                .unwrap();
        }
    }
    book.save(&path).unwrap();
    path
}

fn print(
    input: &Path,
    sheet: Option<SheetSelector>,
    page: PdfPageOptions,
) -> (super::support::Extracted, Option<usize>) {
    let output = input.with_extension("pdf");
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        sheet,
        pdf: page,
        ..ConvertOptions::default()
    };
    let mut last = None;
    let report = iqleb_core::convert(input, &output, &options, |progress| {
        if let Some((written, total)) = progress.page_counts() {
            assert!(written <= total);
            last = Some((written, total));
        }
    })
    .unwrap();
    let pages = report.document.unwrap().pages;
    assert_eq!(
        last.map(|(written, total)| (written as usize, total as usize)),
        pages.map(|pages| (pages, pages))
    );
    (extract(&output), pages)
}

#[test]
fn all_sheets_print_into_one_pdf_in_workbook_order_each_on_new_pages_under_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = workbook(dir.path());
    let (extracted, pages) = print(&input, Some(SheetSelector::All), PdfPageOptions::default());
    assert_eq!(pages, Some(extracted.pages.len()));
    let headings: Vec<&str> = extracted
        .pages
        .iter()
        .map(|page| page[0].as_str())
        .collect();
    let first = |name: &str| {
        headings
            .iter()
            .position(|heading| *heading == name)
            .unwrap()
    };
    assert_eq!((first("Alpha"), first("Beta") < first("Gamma")), (0, true));
    assert!(extracted.pages.len() >= 4);
    for (page, heading) in extracted.pages.iter().zip(&headings) {
        assert_eq!(&page[1], &format!("{heading}-id"));
        assert!(page
            .iter()
            .all(|word| !word.starts_with("Alpha") || *heading == "Alpha" || word == "Alpha"));
    }
    let after_beta: Vec<&&str> = headings[first("Beta")..first("Gamma")].iter().collect();
    assert!(after_beta.iter().all(|heading| ***heading == *"Beta"));
}

#[test]
fn the_name_line_takes_room_from_every_page_of_its_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let input = workbook(dir.path());
    let beta = |sheet| {
        let (extracted, _) = print(&input, Some(sheet), PdfPageOptions::default());
        extracted
            .pages
            .iter()
            .filter(|page| page.iter().any(|word| word == "Beta-id"))
            .count()
    };
    assert_eq!(
        beta(SheetSelector::All),
        beta(SheetSelector::Name("Beta".into())) + 1
    );
}

#[test]
fn one_selected_sheet_prints_without_a_heading_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let input = workbook(dir.path());
    let (extracted, _) = print(
        &input,
        Some(SheetSelector::Name("Gamma".into())),
        PdfPageOptions::default(),
    );
    assert_eq!(extracted.pages.len(), 1);
    assert_eq!(extracted.pages[0][..2], ["Gamma-id", "Gamma-value"]);
    let (default, _) = print(&input, None, PdfPageOptions::default());
    assert_eq!(default.pages[0][..2], ["Alpha-id", "Alpha-value"]);
}

#[test]
fn every_sheet_takes_its_own_orientation_rules_and_header_choice() {
    let dir = tempfile::tempdir().unwrap();
    let input = workbook(dir.path());
    let page = PdfPageOptions::default()
        .with_orientation(PdfOrientation::Landscape)
        .with_repeat_header(false);
    let (extracted, _) = print(&input, Some(SheetSelector::All), page);
    assert!(extracted
        .media
        .iter()
        .all(|media| media == "0 0 841.8898 595.2756"));
    let beta: Vec<&Vec<String>> = extracted
        .pages
        .iter()
        .filter(|page| page[0] == "Beta")
        .collect();
    assert!(beta.len() >= 2);
    assert_eq!(beta[0][1], "Beta-id");
    assert!(beta[1..].iter().all(|page| page[1] != "Beta-id"));
}
