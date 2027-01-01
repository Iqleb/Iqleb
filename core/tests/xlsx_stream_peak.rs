#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const COLUMNS: usize = 16;
const BASE_ROWS: usize = 12_000;
const SCALE: usize = 8;

fn column(index: usize) -> String {
    let mut name = String::new();
    let mut n = index + 1;
    while n > 0 {
        name.insert(0, char::from(b'A' + ((n - 1) % 26) as u8));
        n = (n - 1) / 26;
    }
    name
}

fn mixed_rows(rows: usize) -> String {
    let mut out = String::from(r#"<row r="1">"#);
    for c in 0..COLUMNS {
        let _ = write!(
            out,
            r#"<c r="{}1" t="inlineStr"><is><t>h{c}</t></is></c>"#,
            column(c)
        );
    }
    out.push_str("</row>");
    for row in 2..rows + 2 {
        let _ = write!(out, r#"<row r="{row}">"#);
        for c in 0..COLUMNS {
            let name = column(c);
            match c % 4 {
                0 => {
                    let _ = write!(out, r#"<c r="{name}{row}"><v>{}</v></c>"#, row * c);
                }
                1 => {
                    let _ = write!(
                        out,
                        r#"<c r="{name}{row}" t="inlineStr"><is><t>text {row}</t></is></c>"#
                    );
                }
                2 => {
                    let _ = write!(out, r#"<c r="{name}{row}" t="b"><v>1</v></c>"#);
                }
                _ => {
                    let _ = write!(out, r#"<c r="{name}{row}"><f>1+1</f><v>2</v></c>"#);
                }
            }
        }
        out.push_str("</row>");
    }
    out
}

fn write_workbook(dir: &Path, name: &str, rows: &str) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let parts = [
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string()),
        ("xl/workbook.xml", r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#.to_string()),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#.to_string()),
        ("xl/worksheets/sheet1.xml", format!(r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#)),
    ];
    for (entry, body) in parts {
        zip.start_file(entry, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn converted_peak(book: &Path) -> usize {
    let output = book.with_extension("csv");
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Csv,
        ..Default::default()
    };
    let (_, peak) = peak_of(|| {
        iqleb_core::convert(book, &output, &options, |_| {}).expect("the workbook converts");
    });
    let lines = std::fs::read_to_string(&output).unwrap().lines().count();
    assert!(lines > 1);
    peak
}

#[test]
fn the_peak_heap_of_the_largest_converting_workbook_does_not_follow_its_row_count() {
    let dir = tempfile::tempdir().unwrap();
    let small = write_workbook(dir.path(), "small.xlsx", &mixed_rows(BASE_ROWS));
    let large = write_workbook(dir.path(), "large.xlsx", &mixed_rows(BASE_ROWS * SCALE));
    let small_peak = converted_peak(&small);
    let large_peak = converted_peak(&large);
    println!("peak at N: {small_peak} bytes, at 8N: {large_peak} bytes");
    assert!(
        large_peak < small_peak * 2,
        "peak grew from {small_peak} to {large_peak} bytes for {SCALE} times the rows"
    );
}
