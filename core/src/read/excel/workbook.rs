use std::path::Path;

use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};

use super::super::dimensions::{
    checked_workbook_part, read_entry_checked, shared_sheet_part, shared_sheet_parts,
    METADATA_SCAN_BYTES,
};
use super::element_depth::check_package_depths;
use crate::read::xml_attributes::unchecked_attributes;
use crate::IqlebError;

pub(super) fn part_for(path: &Path, sheet: &str) -> Result<Option<String>, IqlebError> {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Ok(None);
    };
    shared_sheet_part(path, &mut archive, sheet)
}

const PART_SCAN_BYTES: u64 = 8 * 1024 * 1024;

pub(super) fn part_holds_values(path: &Path, sheet: &str, budget: &mut u64) -> Option<bool> {
    part_holds_values_within(path, sheet, budget, PART_SCAN_BYTES)
}

fn part_holds_values_within(
    path: &Path,
    sheet: &str,
    budget: &mut u64,
    part_cap: u64,
) -> Option<bool> {
    check_package_depths(path).ok()?;
    let mut archive = crate::shared_archive::open(path).ok()?;
    let part = shared_sheet_part(path, &mut archive, sheet).ok()??;
    archived_part_holds_values(&mut archive, path, &part, budget, part_cap)
}

pub(super) fn blank_sheets(path: &Path, sheets: &[&str], mut budget: u64) -> usize {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return 0;
    };
    let parts = shared_sheet_parts(path, &mut archive);
    sheets
        .iter()
        .filter_map(|sheet| parts.get(*sheet)?.as_ref().ok())
        .filter(|part| {
            archived_part_holds_values(&mut archive, path, part, &mut budget, PART_SCAN_BYTES)
                == Some(false)
        })
        .count()
}

fn archived_part_holds_values(
    archive: &mut crate::shared_archive::Archive,
    path: &Path,
    part: &str,
    budget: &mut u64,
    part_cap: u64,
) -> Option<bool> {
    let xml = read_entry_checked(archive, path, part, (*budget).min(part_cap)).ok()??;
    *budget -= xml.len() as u64;
    let mut reader = Reader::from_str(&xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => {
                if matches!(tag.local_name().as_ref(), "v" | "is" | "f") {
                    return Some(true);
                }
            }
            Ok(Event::Eof) => return Some(false),
            Err(_) => return None,
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct WorkbookFlags {
    pub(super) date1904: bool,
    pub(super) full_calc_on_load: bool,
}

fn flag_set(tag: &quick_xml::events::BytesStart, name: &str) -> bool {
    unchecked_attributes(tag)
        .flatten()
        .find(|attribute| attribute.key.as_ref() == name)
        .is_some_and(|attribute| {
            attribute
                .normalized_value(XmlVersion::Explicit1_0)
                .is_ok_and(|value| value.trim() == "1" || value.trim().eq_ignore_ascii_case("true"))
        })
}

pub(super) fn flags(path: &Path) -> Result<WorkbookFlags, IqlebError> {
    let Some(memo) = crate::shared_archive::memo(path) else {
        return read_flags(path);
    };
    if let Some(&(date1904, full_calc_on_load)) = memo.flags.get() {
        return Ok(WorkbookFlags {
            date1904,
            full_calc_on_load,
        });
    }
    let found = read_flags(path)?;
    let _ = memo.flags.set((found.date1904, found.full_calc_on_load));
    Ok(found)
}

fn read_flags(path: &Path) -> Result<WorkbookFlags, IqlebError> {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Ok(WorkbookFlags::default());
    };
    let workbook_part =
        checked_workbook_part(&mut archive).map_err(|fault| fault.into_error(path))?;
    let Some(xml) = read_entry_checked(&mut archive, path, &workbook_part, METADATA_SCAN_BYTES)?
    else {
        return Ok(WorkbookFlags::default());
    };
    let mut reader = Reader::from_str(&xml);
    let mut found = WorkbookFlags::default();
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => match tag.local_name().as_ref() {
                "workbookPr" => found.date1904 |= flag_set(&tag, "date1904"),
                "calcPr" => found.full_calc_on_load |= flag_set(&tag, "fullCalcOnLoad"),
                _ => {}
            },
            Ok(Event::Eof) => return Ok(found),
            Err(error) => return Err(IqlebError::read(path, format!("{workbook_part}: {error}"))),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    fn write_sales_xlsx(dir: &Path, leading_empty_cells: usize, value: bool) -> std::path::PathBuf {
        write_sales_xlsx_targeting(dir, leading_empty_cells, value, "worksheets/sheet1.xml")
    }

    fn write_sales_xlsx_targeting(
        dir: &Path,
        leading_empty_cells: usize,
        value: bool,
        target: &str,
    ) -> std::path::PathBuf {
        let rels = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="{target}"/></Relationships>"#
        );
        let path = dir.join("sales.xlsx");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        let parts = [
            (
                "_rels/.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            ("xl/_rels/workbook.xml.rels", &rels),
        ];
        for (entry, body) in parts {
            zip.start_file(entry, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        zip.write_all(br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1">"#).unwrap();
        let cells = br#"<c r="A1" s="1"/>"#.repeat(1024);
        for _ in 0..leading_empty_cells / 1024 {
            zip.write_all(&cells).unwrap();
        }
        if value {
            zip.write_all(br#"<c r="B1"><v>1</v></c>"#).unwrap();
        }
        zip.write_all(b"</row></sheetData></worksheet>").unwrap();
        zip.finish().unwrap();
        path
    }

    const MIB_OF_CELLS: usize = 1024 * 1024 / 18;

    #[test]
    fn a_sheet_part_with_no_value_is_empty_and_charges_the_budget() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_sales_xlsx(dir.path(), 0, false);
        let mut budget = 1 << 20;
        assert_eq!(part_holds_values(&path, "Sales", &mut budget), Some(false));
        assert!(budget < 1 << 20);
    }

    #[test]
    fn a_value_after_five_mebibytes_of_styled_empty_cells_is_still_found() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_sales_xlsx(dir.path(), 5 * MIB_OF_CELLS, true);
        let mut budget = 32 << 20;
        assert_eq!(part_holds_values(&path, "Sales", &mut budget), Some(true));
        assert!(budget < 28 << 20);
    }

    #[test]
    fn a_part_over_the_per_part_cap_is_left_to_the_engine_and_charges_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_sales_xlsx(dir.path(), 16 * MIB_OF_CELLS, false);
        let mut budget = 32 << 20;
        assert_eq!(
            part_holds_values_within(&path, "Sales", &mut budget, 1 << 20),
            None
        );
        assert_eq!(budget, 32 << 20);
    }

    #[test]
    fn a_sheet_target_outside_the_package_is_left_to_the_engine_and_charges_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_sales_xlsx_targeting(dir.path(), 0, true, "../../x.xml");
        let mut budget = 1 << 20;
        assert_eq!(part_holds_values(&path, "Sales", &mut budget), None);
        assert_eq!(budget, 1 << 20);
    }

    #[test]
    fn a_spent_budget_leaves_every_further_part_to_the_engine() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_sales_xlsx(dir.path(), 0, false);
        let mut budget = 0;
        assert_eq!(part_holds_values(&path, "Sales", &mut budget), None);
    }

    fn write_workbook_xml(dir: &Path, workbook_xml: &[u8]) -> std::path::PathBuf {
        let path = dir.join("book.xlsx");
        let file = File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("xl/workbook.xml", opts).unwrap();
        zip.write_all(workbook_xml).unwrap();
        zip.finish().unwrap();
        path
    }

    const NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;

    #[test]
    fn date1904_true_and_uppercase_true_are_recognised() {
        let dir = tempfile::tempdir().unwrap();
        for value in ["1", "true", "TRUE"] {
            let xml = format!(r#"<workbook {NS}><workbookPr date1904="{value}"/></workbook>"#);
            let path = write_workbook_xml(dir.path(), xml.as_bytes());
            assert!(
                flags(&path).unwrap().date1904,
                "date1904=\"{value}\" must be recognised"
            );
        }
    }

    #[test]
    fn date1904_on_a_namespace_prefixed_workbook_pr_is_recognised() {
        let dir = tempfile::tempdir().unwrap();
        for xml in [
            r#"<x:workbook xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:workbookPr date1904="1"/></x:workbook>"#,
            r#"<x:workbook xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:workbookPr date1904="1"/><x:extLst><x:ext uri="{140A7094-0E35-4892-8432-C4D2E57EDEB5}" xmlns:x15="http://schemas.microsoft.com/office/spreadsheetml/2010/11/main"><x15:workbookPr chartTrackingRefBase="1"/></x:ext></x:extLst></x:workbook>"#,
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><workbookPr date1904="1"/><extLst><ext uri="{140A7094-0E35-4892-8432-C4D2E57EDEB5}" xmlns:x15="http://schemas.microsoft.com/office/spreadsheetml/2010/11/main"><x15:workbookPr chartTrackingRefBase="1"/></ext></extLst></workbook>"#,
        ] {
            let path = write_workbook_xml(dir.path(), xml.as_bytes());
            assert!(flags(&path).unwrap().date1904, "{xml}");
        }
    }

    #[test]
    fn date1904_absent_defaults_to_the_1900_system() {
        let dir = tempfile::tempdir().unwrap();
        let xml = format!(r#"<workbook {NS}><sheets/></workbook>"#);
        let path = write_workbook_xml(dir.path(), xml.as_bytes());
        assert!(!flags(&path).unwrap().date1904);
    }

    #[test]
    fn date1904_explicit_false_values_stay_false() {
        let dir = tempfile::tempdir().unwrap();
        for value in ["0", "false"] {
            let xml = format!(r#"<workbook {NS}><workbookPr date1904="{value}"/></workbook>"#);
            let path = write_workbook_xml(dir.path(), xml.as_bytes());
            assert!(
                !flags(&path).unwrap().date1904,
                "date1904=\"{value}\" must not be 1904"
            );
        }
    }

    #[test]
    fn date1904_decodes_references_and_collapses_whitespace() {
        let dir = tempfile::tempdir().unwrap();
        for (value, expected) in [
            ("&#49;", true),
            ("&#x31;", true),
            (" 1 ", true),
            (" true ", true),
            ("&#116;rue", true),
            (
                "	1
", true,
            ),
            ("&#48;", false),
            ("&#x30;", false),
            (" 0 ", false),
            ("&#102;alse", false),
            (" false ", false),
            ("", false),
            ("yes", false),
        ] {
            let xml = format!(r#"<workbook {NS}><workbookPr date1904="{value}"/></workbook>"#);
            let path = write_workbook_xml(dir.path(), xml.as_bytes());
            assert_eq!(
                flags(&path).unwrap().date1904,
                expected,
                "date1904=\"{value}\""
            );
        }
    }

    #[test]
    fn date1904_on_an_unreadable_path_defaults_false() {
        assert!(
            !flags(Path::new("/nonexistent/does-not-exist.xlsx"))
                .unwrap()
                .date1904
        );
    }

    #[test]
    fn full_calc_on_load_is_found_before_and_after_workbook_pr() {
        let dir = tempfile::tempdir().unwrap();
        for body in [
            r#"<calcPr fullCalcOnLoad="1"/><workbookPr date1904="1"/>"#,
            r#"<workbookPr date1904="1"/><sheets/><calcPr calcId="1" fullCalcOnLoad="true"/>"#,
        ] {
            let xml = format!(r#"<workbook {NS}>{body}</workbook>"#);
            let path = write_workbook_xml(dir.path(), xml.as_bytes());
            assert_eq!(
                flags(&path).unwrap(),
                WorkbookFlags {
                    date1904: true,
                    full_calc_on_load: true
                },
                "{body}"
            );
        }
    }

    #[test]
    fn full_calc_on_load_defaults_false_and_false_values_stay_false() {
        let dir = tempfile::tempdir().unwrap();
        for body in [
            "<sheets/>",
            r#"<calcPr calcId="1"/>"#,
            r#"<calcPr fullCalcOnLoad="0"/>"#,
            r#"<calcPr fullCalcOnLoad="false"/>"#,
        ] {
            let xml = format!(r#"<workbook {NS}>{body}</workbook>"#);
            let path = write_workbook_xml(dir.path(), xml.as_bytes());
            assert!(!flags(&path).unwrap().full_calc_on_load, "{body}");
        }
    }

    #[test]
    fn part_for_resolves_a_real_sheet_and_misses_a_missing_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_sales_xlsx(dir.path(), 0, true);
        assert_eq!(
            part_for(&path, "Sales").unwrap().as_deref(),
            Some("xl/worksheets/sheet1.xml")
        );
        assert_eq!(part_for(&path, "Missing").unwrap(), None);
    }
}
