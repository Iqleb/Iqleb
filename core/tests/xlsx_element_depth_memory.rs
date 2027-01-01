#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space;
use crate::common::options::options_for;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use iqleb_core::{convert_to_writer, OutputFormat};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const ADDRESS_SPACE_CAP: u64 = 320 * 1024 * 1024;
const DEPTH: usize = 40_000_000;
const CHUNK_ELEMENTS: usize = 100_000;
const CHILD_ENV: &str = "IQLEB_XLSX_ELEMENT_DEPTH_CHILD";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

fn run_child(test: &str) {
    let output = Command::new(std::env::current_exe().expect("test binary path"))
        .arg("--exact")
        .arg(test)
        .arg("--nocapture")
        .env(CHILD_ENV, "1")
        .output()
        .expect("spawn memory-capped child");
    let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    assert!(crate::common::passed_one_test(&output), "{log}");
}

fn write_workbook(path: &Path, deep_part: &str, close: bool) {
    write_workbook_with(path, deep_part, close, "<a>", "</a>", DEPTH);
}

fn write_workbook_with(
    path: &Path,
    deep_part: &str,
    close: bool,
    open: &str,
    shut: &str,
    count: usize,
) {
    let mut zip = ZipWriter::new(File::create(path).expect("create workbook"));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(true);
    let rels_head =
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">";
    let workbook_rel = "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>";
    let sheet_rel = "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>";
    let parts = [
        (
            "[Content_Types].xml",
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">".to_owned(),
            "<Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>".to_owned(),
        ),
        (
            "_rels/.rels",
            format!("{rels_head}{workbook_rel}"),
            "</Relationships>".to_owned(),
        ),
        (
            "xl/workbook.xml",
            format!("<workbook xmlns=\"{MAIN}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets>"),
            "</workbook>".to_owned(),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!("{rels_head}{sheet_rel}"),
            "</Relationships>".to_owned(),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!("<worksheet xmlns=\"{MAIN}\"><sheetData/>"),
            "</worksheet>".to_owned(),
        ),
    ];
    let opens = open.repeat(CHUNK_ELEMENTS);
    let closes = shut.repeat(CHUNK_ELEMENTS);
    for (name, head, tail) in parts {
        zip.start_file(name, options).expect("start part");
        zip.write_all(head.as_bytes()).expect("write head");
        if name == deep_part {
            for _ in 0..count / CHUNK_ELEMENTS {
                zip.write_all(opens.as_bytes()).expect("write opens");
            }
            if close {
                for _ in 0..count / CHUNK_ELEMENTS {
                    zip.write_all(closes.as_bytes()).expect("write closes");
                }
            }
        }
        if !(name == deep_part && !close) {
            zip.write_all(tail.as_bytes()).expect("write tail");
        }
    }
    zip.finish().expect("finish workbook");
}

fn refuse_under_cap(deep_part: &str, close: bool, entry: fn(&Path) -> Result<(), String>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("deep.xlsx");
    write_workbook(&input, deep_part, close);
    cap_address_space(ADDRESS_SPACE_CAP);
    let message = entry(&input).expect_err("a part nested past the depth limit is refused");
    assert!(
        message.contains(&format!(
            "{deep_part}: XML element depth is 33, above the 32 limit"
        )),
        "{message}"
    );
}

fn convert_entry(input: &Path) -> Result<(), String> {
    let options = options_for(OutputFormat::Csv);
    convert_to_writer(input, &options, &mut Vec::new(), |_| {})
        .map(drop)
        .map_err(|error| error.to_string())
}

fn sheets_entry(input: &Path) -> Result<(), String> {
    iqleb_core::sheets(input)
        .map(drop)
        .map_err(|error| error.to_string())
}

fn sheet_names_entry(input: &Path) -> Result<(), String> {
    iqleb_core::sheet_names(input)
        .map(drop)
        .map_err(|error| error.to_string())
}

macro_rules! capped_refusal {
    ($name:ident, $part:expr, $close:expr) => {
        capped_refusal!($name, $part, $close, convert_entry);
    };
    ($name:ident, $part:expr, $close:expr, $entry:expr) => {
        #[test]
        fn $name() {
            if std::env::var(CHILD_ENV).is_ok() {
                refuse_under_cap($part, $close, $entry);
                return;
            }
            run_child(concat!("xlsx_element_depth_memory::", stringify!($name)));
        }
    };
}

capped_refusal!(
    an_unclosed_deep_ignored_element_is_refused_under_an_address_space_cap,
    "xl/worksheets/sheet1.xml",
    false
);
capped_refusal!(
    a_closed_deep_ignored_element_is_refused_under_an_address_space_cap,
    "xl/worksheets/sheet1.xml",
    true
);
capped_refusal!(
    a_deep_workbook_part_is_refused_under_an_address_space_cap,
    "xl/workbook.xml",
    false
);
capped_refusal!(
    a_deep_closed_workbook_part_is_refused_under_an_address_space_cap,
    "xl/workbook.xml",
    true
);
capped_refusal!(
    a_deep_workbook_relationships_part_is_refused_under_an_address_space_cap,
    "xl/_rels/workbook.xml.rels",
    false
);
capped_refusal!(
    a_deep_closed_workbook_relationships_part_is_refused_under_an_address_space_cap,
    "xl/_rels/workbook.xml.rels",
    true
);
capped_refusal!(
    a_deep_package_relationships_part_is_refused_under_an_address_space_cap,
    "_rels/.rels",
    false
);
capped_refusal!(
    a_deep_content_types_part_is_refused_under_an_address_space_cap,
    "[Content_Types].xml",
    false
);
capped_refusal!(
    sheets_refuses_a_deep_workbook_part_under_an_address_space_cap,
    "xl/workbook.xml",
    false,
    sheets_entry
);
capped_refusal!(
    sheets_refuses_a_deep_workbook_relationships_part_under_an_address_space_cap,
    "xl/_rels/workbook.xml.rels",
    false,
    sheets_entry
);
capped_refusal!(
    sheet_names_refuses_a_deep_package_relationships_part_under_an_address_space_cap,
    "_rels/.rels",
    false,
    sheet_names_entry
);

#[test]
fn a_data_check_on_a_deep_workbook_part_stays_flat_under_an_address_space_cap() {
    if std::env::var(CHILD_ENV).is_err() {
        run_child("xlsx_element_depth_memory::a_data_check_on_a_deep_workbook_part_stays_flat_under_an_address_space_cap");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("deep.xlsx");
    write_workbook(&input, "xl/workbook.xml", false);
    cap_address_space(ADDRESS_SPACE_CAP);
    assert!(iqleb_core::sheet_may_hold_data(
        &input,
        "Sheet1",
        &mut (1 << 30)
    ));
}

const WIDE_ELEMENTS: usize = 80_000_000;

#[test]
fn a_wide_part_is_checked_in_constant_memory_under_an_address_space_cap() {
    if std::env::var(CHILD_ENV).is_err() {
        run_child("xlsx_element_depth_memory::a_wide_part_is_checked_in_constant_memory_under_an_address_space_cap");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("wide.xlsx");
    write_workbook_with(
        &input,
        "xl/_rels/workbook.xml.rels",
        true,
        "<b/>",
        "",
        WIDE_ELEMENTS,
    );
    cap_address_space(ADDRESS_SPACE_CAP);
    let message = sheets_entry(&input).err().unwrap_or_default();
    assert!(!message.contains("memory allocation"), "{message}");
}
