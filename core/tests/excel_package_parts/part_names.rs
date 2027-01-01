use super::support::*;
use crate::common;
use crate::excel_support::{jsonl_of, write_workbook_with_extras};
use common::convert_to;
use iqleb_core::{inspect, OutputFormat};
use rust_xlsxwriter::{Format, Workbook};
use std::path::{Path, PathBuf};

fn write_namespaced_workbook(dir: &Path, name: &str, p: &str, r: &str, date1904: bool) -> PathBuf {
    const SPREADSHEETML: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const RELATIONSHIPS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    let xmlns = match p.strip_suffix(':') {
        Some(prefix) => format!("xmlns:{prefix}"),
        None => "xmlns".to_string(),
    };
    let (workbook_pr, epoch_offset) = if date1904 {
        (format!(r#"<{p}workbookPr date1904="1"/>"#), 1_462)
    } else {
        (String::new(), 0)
    };
    let (first, second) = (45_306 - epoch_offset, 45_078 - epoch_offset);
    let workbook = format!(
        r#"<{p}workbook {xmlns}="{SPREADSHEETML}" xmlns:{r}="{RELATIONSHIPS}">{workbook_pr}<{p}sheets><{p}sheet name="Report" sheetId="1" {r}:id="rId1"/></{p}sheets></{p}workbook>"#
    );
    let styles = format!(
        r#"<{p}styleSheet {xmlns}="{SPREADSHEETML}"><{p}numFmts count="1"><{p}numFmt numFmtId="164" formatCode="yyyy-mm-dd"/></{p}numFmts><{p}cellXfs count="2"><{p}xf numFmtId="0"/><{p}xf numFmtId="164"/></{p}cellXfs></{p}styleSheet>"#
    );
    let shared_strings = format!(
        r#"<{p}sst {xmlns}="{SPREADSHEETML}"><{p}si><{p}t>Amina</{p}t></{p}si><{p}si><{p}r><{p}t>Om</{p}t></{p}r><{p}r><{p}t>ar</{p}t></{p}r></{p}si></{p}sst>"#
    );
    let sheet = format!(
        r#"<{p}worksheet {xmlns}="{SPREADSHEETML}"><{p}dimension ref="A1:C3"/><{p}sheetData><{p}row r="1"><{p}c r="A1" t="inlineStr"><{p}is><{p}t>id</{p}t></{p}is></{p}c><{p}c r="B1" t="inlineStr"><{p}is><{p}t>name</{p}t></{p}is></{p}c><{p}c r="C1" t="inlineStr"><{p}is><{p}t>joined</{p}t></{p}is></{p}c></{p}row><{p}row r="2"><{p}c r="A2"><{p}v>1</{p}v></{p}c><{p}c r="B2" t="s"><{p}v>0</{p}v></{p}c><{p}c r="C2" s="1"><{p}v>{first}</{p}v></{p}c></{p}row><{p}row r="3"><{p}c r="A3"><{p}v>2</{p}v></{p}c><{p}c r="B3" t="s"><{p}v>1</{p}v></{p}c><{p}c r="C3" s="1"><{p}v>{second}</{p}v></{p}c></{p}row></{p}sheetData></{p}worksheet>"#
    );
    write_workbook_with_extras(
        dir,
        name,
        &sheet,
        Some(&styles),
        Some(&shared_strings),
        Some(&workbook),
    )
}

#[test]
fn namespace_prefixed_workbook_parts_read_like_unprefixed_ones() {
    let dir = tempfile::tempdir().unwrap();
    for (epoch, date1904) in [("1900", false), ("1904", true)] {
        let control =
            write_namespaced_workbook(dir.path(), &format!("control_{epoch}"), "", "r", date1904);
        let info = serde_json::to_value(inspect(&control, None).unwrap()).unwrap();
        let csv = std::fs::read_to_string(convert_to(&control, OutputFormat::Csv)).unwrap();
        assert_eq!(
            csv, "id,name,joined\n1,Amina,2024-01-15\n2,Omar,2023-06-01\n",
            "{epoch}"
        );

        for (variant, p, r) in [
            ("x_elements", "x:", "r"),
            ("ns1_relationship_id", "", "ns1"),
            ("ns0_elements_ns1_relationship_id", "ns0:", "ns1"),
        ] {
            let name = format!("{variant}_{epoch}");
            let book = write_namespaced_workbook(dir.path(), &name, p, r, date1904);
            assert_eq!(
                iqleb_core::sheet_names(&book).unwrap(),
                ["Report"],
                "{name}"
            );
            assert_eq!(
                serde_json::to_value(inspect(&book, None).unwrap()).unwrap(),
                info,
                "{name}"
            );
            assert_eq!(
                std::fs::read_to_string(convert_to(&book, OutputFormat::Csv)).unwrap(),
                csv,
                "{name}"
            );
        }
    }
}

fn xlsx_with_renamed_entry(dir: &Path, source: &Path, from: &str, to: &str) -> PathBuf {
    let renamed = dir.join(format!("renamed-{}.xlsx", to.replace('/', "_")));
    let mut archive = zip::ZipArchive::new(std::fs::File::open(source).unwrap()).unwrap();
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&renamed).unwrap());
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).unwrap();
        if entry.name().unwrap() == from {
            writer.raw_copy_file_rename(entry, to).unwrap();
        } else {
            writer.raw_copy_file(entry).unwrap();
        }
    }
    writer.finish().unwrap();
    renamed
}

fn dates_and_strings_workbook(dir: &Path) -> PathBuf {
    let path = dir.join("plain.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "id").unwrap();
    sheet.write_string(0, 1, "name").unwrap();
    sheet.write_string(0, 2, "joined").unwrap();
    sheet.write_number(1, 0, 1.0).unwrap();
    sheet.write_string(1, 1, "Amina").unwrap();
    let date = chrono::NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    sheet
        .write_datetime_with_format(1, 2, date, &Format::new().set_num_format("yyyy-mm-dd"))
        .unwrap();
    workbook.save(&path).unwrap();
    path
}

fn assert_renamed_part_converts_like_plain(from: &str, to: &str) {
    let dir = tempfile::tempdir().unwrap();
    let plain = dates_and_strings_workbook(dir.path());
    let expected = jsonl_of(&plain, dir.path());
    assert_eq!(
        expected,
        vec![r#"{"id":1,"name":"Amina","joined":"2024-01-15"}"#]
    );
    let renamed = xlsx_with_renamed_entry(dir.path(), &plain, from, to);
    assert_eq!(jsonl_of(&renamed, dir.path()), expected);
}

#[test]
fn xlsx_styles_part_with_different_case_still_types_dates() {
    assert_renamed_part_converts_like_plain("xl/styles.xml", "xl/Styles.xml");
}

#[test]
fn xlsx_shared_strings_part_with_different_case_still_resolves_strings() {
    assert_renamed_part_converts_like_plain("xl/sharedStrings.xml", "xl/SharedStrings.xml");
}

#[test]
fn xlsx_worksheet_part_with_different_case_is_still_found() {
    assert_renamed_part_converts_like_plain("xl/worksheets/sheet1.xml", "xl/worksheets/Sheet1.xml");
}

#[test]
fn relationship_targets_match_part_names_without_regard_to_case() {
    assert_follows(
        "case",
        Layout {
            office: "XL/Book.xml",
            workbook: "xl/book.xml",
            strings_target: Some("Strings.XML"),
            strings: "xl/strings.xml",
            styles_target: Some("THEME/Fmt.xml"),
            styles: "xl/theme/fmt.xml",
            quirks: Quirks::default(),
        },
    );
    assert_follows(
        "case_conventional",
        Layout {
            strings_target: None,
            strings: "xl/SharedStrings.xml",
            styles_target: None,
            styles: "XL/Styles.xml",
            ..CONVENTIONAL
        },
    );
}
