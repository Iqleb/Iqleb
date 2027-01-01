#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

const ADDRESS_SPACE_CAP: u64 = 512 * 1024 * 1024;
const ROWS: u32 = 1_048_575;
const COLS: u32 = 65;

const CHILD_ENV: &str = "IQLEB_SCL1_MEMORY_CHILD";

#[test]
#[ignore = "generates and streams ~68M cells; run manually before a PR touching the streaming .xlsx reader"]
fn a_workbook_past_the_old_cell_ceiling_converts_under_a_hard_memory_cap() {
    if std::env::var(CHILD_ENV).is_ok() {
        run_under_cap();
        return;
    }

    let exe = std::env::current_exe().expect("test binary path");
    let output = Command::new(exe)
        .arg("--exact")
        .arg("excel_streaming_memory::a_workbook_past_the_old_cell_ceiling_converts_under_a_hard_memory_cap")
        .arg("--ignored")
        .arg("--nocapture")
        .env(CHILD_ENV, "1")
        .output()
        .expect("spawn memory-capped child");

    let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    assert!(
        crate::common::passed_one_test(&output),
        "conversion under a {} MiB address-space cap must succeed — the \
         streaming reader must not materialise the whole sheet:\n{log}",
        ADDRESS_SPACE_CAP / (1024 * 1024)
    );
}

fn run_under_cap() {
    cap_address_space(ADDRESS_SPACE_CAP);

    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("big.xlsx");
    write_large_workbook(&input);

    let output = dir.path().join("big.csv");
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Csv,
        ..Default::default()
    };
    let report = iqleb_core::convert(&input, &output, &options, |_| {})
        .expect("conversion must succeed under the address-space cap");
    assert_eq!(u32::try_from(report.rows).unwrap(), ROWS);
}

fn write_large_workbook(path: &Path) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("_rels/.rels", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#,
    )
    .unwrap();

    zip.start_file("xl/workbook.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="Big" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#,
    )
    .unwrap();

    zip.start_file("xl/_rels/workbook.xml.rels", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#,
    )
    .unwrap();

    zip.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
    let dimension = format!("A1:{}{}", column_name(COLS), ROWS + 1);
    write!(
        zip,
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="{dimension}"/><sheetData>"#
    )
    .unwrap();

    let columns: Vec<String> = (1..=COLS).map(column_name).collect();

    let mut header = String::from("<row r=\"1\">");
    for (col, name) in columns.iter().enumerate() {
        let _ = write!(
            header,
            "<c r=\"{name}1\" t=\"inlineStr\"><is><t>c{}</t></is></c>",
            col + 1
        );
    }
    header.push_str("</row>");
    zip.write_all(header.as_bytes()).unwrap();

    let cell_prefixes: Vec<String> = columns
        .iter()
        .map(|name| format!("<c r=\"{name}"))
        .collect();
    let mut row_buf = String::with_capacity(
        32 + cell_prefixes.iter().map(String::len).sum::<usize>() + 24 * COLS as usize,
    );
    for row in 2..=(ROWS + 1) {
        row_buf.clear();
        let row_number = row.to_string();
        row_buf.push_str("<row r=\"");
        row_buf.push_str(&row_number);
        row_buf.push_str("\">");
        for prefix in &cell_prefixes {
            row_buf.push_str(prefix);
            row_buf.push_str(&row_number);
            row_buf.push_str("\"><v>1</v></c>");
        }
        row_buf.push_str("</row>");
        zip.write_all(row_buf.as_bytes()).unwrap();
    }
    zip.write_all(b"</sheetData></worksheet>").unwrap();
    zip.finish().unwrap();
}

fn column_name(mut col: u32) -> String {
    let mut bytes = Vec::new();
    while col > 0 {
        col -= 1;
        bytes.push(b'A' + (col % 26) as u8);
        col /= 26;
    }
    bytes.reverse();
    String::from_utf8(bytes).unwrap()
}

#[test]
fn explicit_fixture_references_use_excel_column_names() {
    assert_eq!(column_name(1), "A");
    assert_eq!(column_name(26), "Z");
    assert_eq!(column_name(27), "AA");
    assert_eq!(column_name(COLS), "BM");
}
