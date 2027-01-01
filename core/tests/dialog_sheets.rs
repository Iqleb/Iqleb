use crate::common;
use crate::common::csv_text::sheet_csv as csv_of;

use common::schema_of;
use iqleb_core::{inspect, SheetSelector};
use std::path::{Path, PathBuf};

fn stage(dir: &Path, name: &str) -> PathBuf {
    let staged = dir.join(name);
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/dialog-sheets")
            .join(name),
        &staged,
    )
    .expect("copy fixture");
    staged
}

#[test]
fn without_a_selector_the_first_worksheet_is_read_past_a_leading_dialog_sheet() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["dialog_first.xlsx", "dialog_last.xlsx"] {
        let book = stage(dir.path(), name);
        let info = inspect(&book, None).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            schema_of(&info),
            [("h".to_string(), "integer".to_string())],
            "{name}"
        );
        assert_eq!(info.sheet_names, ["Data"], "{name}");
        assert_eq!(iqleb_core::sheet_names(&book).unwrap(), ["Data"], "{name}");
        let csv = csv_of(&book, None).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(csv, "h\n1\n", "{name}");
    }
}

#[test]
fn a_dialog_sheet_selected_by_name_or_index_is_refused_as_a_dialog_sheet() {
    let dir = tempfile::tempdir().unwrap();
    for (name, index) in [("dialog_first.xlsx", 0), ("dialog_last.xlsx", 1)] {
        let book = stage(dir.path(), name);
        for selector in [
            SheetSelector::Name("Dialog1".into()),
            SheetSelector::Index(index),
        ] {
            let error = csv_of(&book, Some(selector.clone())).expect_err(name);
            assert_eq!(error.kind(), "empty-input", "{name} {selector:?}: {error}");
            assert!(
                error
                    .to_string()
                    .ends_with("sheet 'Dialog1' is a dialog sheet, which holds no cells."),
                "{name} {selector:?}: {error}"
            );
        }
    }
}

#[test]
fn a_workbook_of_one_dialog_sheet_is_refused_as_a_dialog_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let book = stage(dir.path(), "dialog_only.xlsx");
    for sheet in [None, Some(SheetSelector::Name("Dialog1".into()))] {
        let error = csv_of(&book, sheet).unwrap_err();
        assert_eq!(error.kind(), "empty-input", "{error}");
        assert!(
            error
                .to_string()
                .ends_with("sheet 'Dialog1' is a dialog sheet, which holds no cells."),
            "{error}"
        );
    }
}

#[test]
fn a_macro_sheet_is_skipped_by_default_and_refused_when_selected() {
    let dir = tempfile::tempdir().unwrap();
    let book = stage(dir.path(), "macro_first.xlsx");
    macro_sheet_is_left_out_and_refused(&book, "macro_first");
}

#[test]
fn a_truncated_worksheet_part_is_still_refused_as_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let book = stage(dir.path(), "truncated.xlsx");
    let error = csv_of(&book, None).unwrap_err();
    assert!(error.to_string().contains("truncated sheet XML"), "{error}");
}

fn rewritten(book: &Path, name: &str, drop: &str, from: &str, to: &str) -> PathBuf {
    use std::io::{Read, Write};
    let out = book.with_file_name(name);
    let mut archive = zip::ZipArchive::new(std::fs::File::open(book).unwrap()).unwrap();
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&out).unwrap());
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        if entry.name().unwrap() == drop {
            continue;
        }
        let mut body = String::new();
        entry.read_to_string(&mut body).unwrap();
        writer
            .start_file(
                entry.name().unwrap(),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        writer.write_all(body.replace(from, to).as_bytes()).unwrap();
    }
    writer.finish().unwrap();
    out
}

fn macro_sheet_is_left_out_and_refused(book: &Path, label: &str) {
    assert_eq!(csv_of(book, None).unwrap(), "h\n1\n", "{label}");
    assert_eq!(iqleb_core::sheet_names(book).unwrap(), ["Data"], "{label}");
    let listed = iqleb_core::sheets(book).unwrap();
    assert_eq!(listed[0].kind, iqleb_core::SheetKind::Macro, "{label}");
    assert_eq!(listed[1].kind, iqleb_core::SheetKind::Worksheet, "{label}");
    for selector in [
        SheetSelector::Name("Macro1".into()),
        SheetSelector::Index(0),
    ] {
        let error = csv_of(book, Some(selector.clone())).unwrap_err();
        assert_eq!(error.kind(), "empty-input", "{label} {selector:?}: {error}");
        assert!(
            error
                .to_string()
                .ends_with("sheet 'Macro1' is a macro sheet, which Iqleb does not read."),
            "{label} {selector:?}: {error}"
        );
    }
}

#[test]
fn a_macro_sheet_is_recognised_whatever_the_spelling_of_its_relationship_type() {
    let dir = tempfile::tempdir().unwrap();
    let base = stage(dir.path(), "macro_first.xlsx");
    for (label, spelling) in [
        (
            "ms",
            "http://schemas.microsoft.com/office/2006/relationships/xlMacrosheet",
        ),
        (
            "intl",
            "http://schemas.microsoft.com/office/2006/relationships/xlIntlMacrosheet",
        ),
        (
            "upper",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/MACROSHEET",
        ),
    ] {
        let book = rewritten(
            &base,
            &format!("{label}.xlsx"),
            "",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/macrosheet\"",
            &format!("{spelling}\""),
        );
        macro_sheet_is_left_out_and_refused(&book, label);
    }
}

#[test]
fn an_xls_macro_sheet_is_treated_like_an_xlsx_macro_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dialog-sheets/two_sheets.xls"),
    )
    .unwrap();
    let record = bytes
        .windows(2)
        .position(|window| window == [0x85, 0x00])
        .unwrap();
    bytes[record + 4 + 5] = 1;
    let book = dir.path().join("macro.xls");
    std::fs::write(&book, bytes).unwrap();
    macro_sheet_is_left_out_and_refused(&book, "xls");
}

#[test]
fn a_package_without_a_workbook_part_is_refused_the_same_way_whatever_the_selection() {
    let dir = tempfile::tempdir().unwrap();
    let base = stage(dir.path(), "dialog_only.xlsx");
    let book = rewritten(&base, "noworkbook.xlsx", "xl/workbook.xml", "", "");
    let errors = [
        csv_of(&book, None).unwrap_err(),
        csv_of(&book, Some(SheetSelector::Index(0))).unwrap_err(),
        csv_of(&book, Some(SheetSelector::Name("Data".into()))).unwrap_err(),
        inspect(&book, Some(&SheetSelector::Index(0))).unwrap_err(),
        iqleb_core::sheets(&book).unwrap_err(),
        iqleb_core::sheet_names(&book).unwrap_err(),
    ];
    for error in errors {
        let text = error.to_string();
        assert_eq!(error.kind(), "invalid-data", "{text}");
        assert!(text.contains("xl/workbook.xml"), "{text}");
        assert!(!text.contains("Sheet index"), "{text}");
    }
}
