use std::path::Path;

use iqleb_core::{ConvertOptions, SheetSelector};

use crate::common::write_file;

use super::support::{extract, fixture, pdf_options, to_pdf};
use super::workbooks::{
    builders, grid, ods_from, ods_styles, ods_table, sheet_xml, xls_sheet, xls_window, xlsb_flags,
    xlsb_from, xlsb_sheet, xlsx_from, xlsx_views, Grid, Mark,
};
use crate::common::xls_book::write_xls_sheets;

struct Printed {
    lines: Vec<String>,
    starts: Vec<f32>,
    width: f32,
}

impl Printed {
    fn x(&self, text: &str) -> f32 {
        let at = self.lines.iter().position(|line| line == text).unwrap();
        self.starts[at]
    }
}

fn print(book: &Path, dir: &Path, sheet: Option<&str>) -> Printed {
    let output = dir.join(format!(
        "{}.pdf",
        book.file_name().unwrap().to_string_lossy()
    ));
    let options = ConvertOptions {
        sheet: sheet.map(|name| SheetSelector::Name(name.to_string())),
        ..pdf_options()
    };
    iqleb_core::convert(book, &output, &options, |_| {}).unwrap();
    let extracted = extract(&output);
    Printed {
        lines: extracted.pages[0].clone(),
        starts: extracted.starts[0].clone(),
        width: extracted.media[0]
            .split(' ')
            .nth(2)
            .unwrap()
            .parse()
            .unwrap(),
    }
}

fn left_to_right(printed: &Printed) -> bool {
    printed.x("head1") < printed.x("head2")
        && printed.x("head2") < printed.x("head3")
        && printed.x("head1") < 100.0
}

fn right_to_left(printed: &Printed) -> bool {
    printed.x("head3") < printed.x("head2")
        && printed.x("head2") < printed.x("head1")
        && printed.x("head1") > printed.width - 100.0
}

#[test]
fn a_right_to_left_sheet_of_each_workbook_format_prints_column_one_at_the_right_edge() {
    let dir = tempfile::tempdir().unwrap();
    let cells = grid(3, 3);
    for (extension, build) in builders() {
        let book = build(
            dir.path(),
            &format!("on.{extension}"),
            &[("S", Mark::On, &cells)],
        );
        let printed = print(&book, dir.path(), None);
        assert!(right_to_left(&printed), "{extension}");
        assert_eq!(
            printed.lines[..3],
            ["head3", "head2", "head1"],
            "{extension}"
        );
    }
}

#[test]
fn a_left_to_right_workbook_prints_the_bytes_of_the_same_table_without_any_flag() {
    let dir = tempfile::tempdir().unwrap();
    let cells = grid(3, 3);
    let csv = write_file(
        dir.path(),
        "plain.csv",
        cells
            .iter()
            .map(|row| row.join(",") + "\n")
            .collect::<String>(),
    );
    let (_, _) = to_pdf(&csv, dir.path());
    let reference = std::fs::read(dir.path().join("plain.csv.pdf")).unwrap();
    for (extension, build) in builders() {
        for mark in [Mark::Absent, Mark::Off] {
            let book = build(
                dir.path(),
                &format!("ltr.{extension}"),
                &[("S", mark, &cells)],
            );
            let (pdf, _) = to_pdf(&book, dir.path());
            assert!(std::fs::read(pdf).unwrap() == reference, "{extension}");
        }
        let book = build(
            dir.path(),
            &format!("ltr.{extension}"),
            &[("S", Mark::Off, &cells)],
        );
        assert!(
            left_to_right(&print(&book, dir.path(), None)),
            "{extension}"
        );
    }
}

#[test]
fn only_the_selected_sheet_decides_the_direction() {
    let dir = tempfile::tempdir().unwrap();
    let cells = grid(3, 2);
    for (extension, build) in builders() {
        let book = build(
            dir.path(),
            &format!("two.{extension}"),
            &[("Left", Mark::Off, &cells), ("Right", Mark::On, &cells)],
        );
        assert!(
            left_to_right(&print(&book, dir.path(), None)),
            "{extension}"
        );
        assert!(
            left_to_right(&print(&book, dir.path(), Some("Left"))),
            "{extension}"
        );
        assert!(
            right_to_left(&print(&book, dir.path(), Some("Right"))),
            "{extension}"
        );
    }
}

#[test]
fn a_wide_right_to_left_sheet_takes_its_column_bands_from_the_right() {
    let dir = tempfile::tempdir().unwrap();
    let cells: Grid = (0..3)
        .map(|row| {
            (1..=14)
                .map(|column| format!("column {column} row {row} padded to a wide column"))
                .collect()
        })
        .collect();
    let book = xlsx_from(
        dir.path(),
        "wide.xlsx",
        &[("S", sheet_xml(&cells, xlsx_views(Mark::On)))],
    );
    let (pdf, _) = to_pdf(&book, dir.path());
    let extracted = extract(&pdf);
    let mut bands = Vec::new();
    for (page, starts) in extracted.pages.iter().zip(&extracted.starts) {
        let header: Vec<(usize, f32)> = page
            .iter()
            .zip(starts)
            .filter(|(line, _)| line.ends_with("row 0 padded to a wide column"))
            .map(|(line, x)| (line.split(' ').nth(1).unwrap().parse().unwrap(), *x))
            .collect();
        assert!(header
            .windows(2)
            .all(|pair| pair[0].0 > pair[1].0 && pair[0].1 < pair[1].1));
        if bands.last() != Some(&header.iter().map(|(n, _)| *n).collect::<Vec<_>>()) {
            bands.push(header.iter().map(|(n, _)| *n).collect());
        }
    }
    assert!(bands.len() >= 2);
    let mut seen: Vec<usize> = bands.iter().flatten().copied().collect();
    assert_eq!(bands[0].last(), Some(&1));
    seen.sort_unstable();
    assert_eq!(seen, (1..=14).collect::<Vec<_>>());
    assert!(bands
        .windows(2)
        .all(|pair| pair[0].first().unwrap() < pair[1].last().unwrap()));
}

#[test]
fn text_in_a_right_to_left_sheet_is_right_aligned_in_its_cell() {
    let dir = tempfile::tempdir().unwrap();
    let cells: Grid = vec![
        vec!["a header that makes the column wide".into()],
        vec!["x".into()],
    ];
    let mirrored = xlsx_from(
        dir.path(),
        "right.xlsx",
        &[("S", sheet_xml(&cells, xlsx_views(Mark::On)))],
    );
    let plain = xlsx_from(
        dir.path(),
        "left.xlsx",
        &[("S", sheet_xml(&cells, xlsx_views(Mark::Off)))],
    );
    let right = print(&mirrored, dir.path(), None);
    let left = print(&plain, dir.path(), None);
    assert!(right.x("x") > right.x("a header that makes the column wide") + 100.0);
    assert!(left.x("x") == left.x("a header that makes the column wide"));
}

#[test]
fn delimited_text_keeps_left_to_right_even_with_a_right_to_left_header() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "arabic.csv", "اسم,عمر,مدينة\nx,1,y\n");
    let (pdf, _) = to_pdf(&csv, dir.path());
    let extracted = extract(&pdf);
    let starts = &extracted.starts[0][..3];
    assert!(starts[0] < starts[1] && starts[1] < starts[2]);
}

#[test]
fn a_flag_that_is_not_a_true_boolean_or_comes_after_the_data_keeps_left_to_right() {
    let dir = tempfile::tempdir().unwrap();
    let cells = grid(3, 2);
    let view = |value: &str| {
        format!(r#"<sheetViews><sheetView workbookViewId="0" rightToLeft="{value}"/></sheetViews>"#)
    };
    for (value, mirrored) in [
        ("1", true),
        ("true", true),
        ("0", false),
        ("false", false),
        ("2", false),
        ("yes", false),
        ("TRUE", false),
        ("", false),
    ] {
        let book = xlsx_from(
            dir.path(),
            "flag.xlsx",
            &[("S", sheet_xml(&cells, &view(value)))],
        );
        let printed = print(&book, dir.path(), None);
        assert_eq!(right_to_left(&printed), mirrored, "{value:?}");
        assert_eq!(left_to_right(&printed), !mirrored, "{value:?}");
    }
    let after =
        sheet_xml(&cells, "").replace("</sheetData>", &format!("</sheetData>{}", view("1")));
    let book = xlsx_from(dir.path(), "after.xlsx", &[("S", after)]);
    assert!(left_to_right(&print(&book, dir.path(), None)));
    let prefixed = sheet_xml(&cells, "").replace(
        "<sheetData>",
        r#"<x:sheetViews xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetView rightToLeft="1"/></x:sheetViews><sheetData>"#,
    );
    let book = xlsx_from(dir.path(), "prefixed.xlsx", &[("S", prefixed)]);
    assert!(right_to_left(&print(&book, dir.path(), None)));
}

#[test]
fn an_ods_style_mirrors_a_table_only_by_a_right_to_left_table_writing_mode() {
    let dir = tempfile::tempdir().unwrap();
    let cells = grid(3, 2);
    let style = |name: &str, family: &str, properties: &str, mode: &str| {
        format!(
            r#"<style:style style:name="{name}" style:family="{family}"><style:{properties} style:writing-mode="{mode}"/></style:style>"#
        )
    };
    for (name, family, properties, mode, mirrored) in [
        ("ta1", "table", "table-properties", "rl-tb", true),
        ("ta1", "table", "table-properties", "rl", true),
        ("ta1", "table", "table-properties", "page", false),
        ("ta1", "table", "table-properties", "tb-rl", false),
        ("ta1", "table", "table-properties", "lr-tb", false),
        ("ta1", "table", "paragraph-properties", "rl-tb", false),
        ("ta1", "paragraph", "table-properties", "rl-tb", false),
        ("other", "table", "table-properties", "rl-tb", false),
    ] {
        let book = ods_from(
            dir.path(),
            "style.ods",
            &style(name, family, properties, mode),
            &ods_table("S", Some("ta1"), &cells),
        );
        let printed = print(&book, dir.path(), None);
        assert_eq!(
            right_to_left(&printed),
            mirrored,
            "{name} {family} {properties} {mode}"
        );
    }
    let styles = format!(
        "{}{}",
        ods_styles(Mark::Off),
        style("ta2", "table", "table-properties", "rl-tb")
    );
    let tables = format!(
        "{}{}",
        ods_table("Left", Some("ta1"), &cells),
        ods_table("Right", Some("ta2"), &cells)
    );
    let book = ods_from(dir.path(), "two.ods", &styles, &tables);
    assert!(left_to_right(&print(&book, dir.path(), None)));
    assert!(right_to_left(&print(&book, dir.path(), Some("Right"))));
}

#[test]
fn an_xls_window_record_mirrors_the_sheet_only_by_its_arabic_flag() {
    let dir = tempfile::tempdir().unwrap();
    let cells = grid(3, 2);
    for (flags, mirrored) in [
        (0x0040u16, true),
        (0x06F6, true),
        (0x06B6, false),
        (0xFFBF, false),
    ] {
        let window = xls_window(flags);
        let book = write_xls_sheets(
            dir.path(),
            "flags.xls",
            &[("S", xls_sheet(&cells, Some(&window)))],
        );
        assert_eq!(
            right_to_left(&print(&book, dir.path(), None)),
            mirrored,
            "{flags:#06x}"
        );
    }
    let book = write_xls_sheets(
        dir.path(),
        "short.xls",
        &[("S", xls_sheet(&cells, Some(&[0x40])))],
    );
    assert!(left_to_right(&print(&book, dir.path(), None)));
}

#[test]
fn an_xlsb_view_record_mirrors_the_sheet_only_by_its_right_to_left_bit() {
    let dir = tempfile::tempdir().unwrap();
    let cells = grid(3, 2);
    for (flags, mirrored) in [
        (0x0020u16, true),
        (0x0DFC, true),
        (0x0DDC, false),
        (0xFFDF, false),
    ] {
        let sheet = xlsb_sheet(&cells, Some(&xlsb_flags(flags)), false);
        let book = xlsb_from(dir.path(), "flags.xlsb", &[("S", sheet)]);
        assert_eq!(
            right_to_left(&print(&book, dir.path(), None)),
            mirrored,
            "{flags:#06x}"
        );
    }
    let short = xlsb_sheet(&cells, Some(&[0x20]), false);
    let book = xlsb_from(dir.path(), "short.xlsb", &[("S", short)]);
    assert!(left_to_right(&print(&book, dir.path(), None)));
    let late = xlsb_sheet(&cells, Some(&xlsb_flags(0x0DFC)), true);
    let book = xlsb_from(dir.path(), "late.xlsb", &[("S", late)]);
    assert!(left_to_right(&print(&book, dir.path(), None)));
}

#[test]
fn a_fixed_right_to_left_sheet_writes_the_pinned_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("rtl-sheet.pdf");
    let options = iqleb_core::ConvertOptions {
        pdf: iqleb_core::PdfPageOptions::new(iqleb_core::PdfPageSize::A4, 10).unwrap(),
        ..pdf_options()
    };
    iqleb_core::convert(&fixture("rtl-sheet.xlsx"), &output, &options, |_| {}).unwrap();
    assert!(
        std::fs::read(&output).unwrap() == std::fs::read(fixture("rtl-sheet.pdf")).unwrap(),
        "the PDF for rtl-sheet.xlsx changed; inspect it, then replace core/tests/fixtures/text-layout/rtl-sheet.pdf with `iqleb convert rtl-sheet.xlsx --to pdf --margin 10`"
    );
}
