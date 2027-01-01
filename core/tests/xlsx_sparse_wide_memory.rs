#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::io::Write as _;
use std::path::Path;

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const ROWS: u32 = 8_192;
const CAP: usize = 512 * 1024 * 1024;

#[test]
fn one_cell_per_row_far_right_stays_under_the_memory_cap() {
    let dir = tempfile::tempdir().unwrap();
    for column in ["FBJ", "XFD"] {
        let input = dir.path().join(format!("sparse_{column}.xlsx"));
        write_sparse_workbook(&input, column);

        let (_, peak) = peak_of(|| {
            let inspection = iqleb_core::inspect(&input, None).expect("inspect succeeds");
            assert_eq!(inspection.row_count, Some(u64::from(ROWS)));
        });
        eprintln!("inspect {column}: peak heap {} MiB", peak >> 20);
        assert!(peak < CAP, "inspect {column} peak {} MiB", peak >> 20);

        let output = dir.path().join(format!("sparse_{column}.csv"));
        let options = iqleb_core::ConvertOptions {
            to: iqleb_core::OutputFormat::Csv,
            ..Default::default()
        };
        let (_, peak) = peak_of(|| {
            let report = iqleb_core::convert(&input, &output, &options, |_| {})
                .expect("conversion succeeds");
            assert_eq!(report.rows, u64::from(ROWS));
        });
        eprintln!("convert {column}: peak heap {} MiB", peak >> 20);
        assert!(peak < CAP, "convert {column} peak {} MiB", peak >> 20);
    }
}

fn write_sparse_workbook(path: &Path, column: &str) {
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
  <sheets><sheet name="Sparse" sheetId="1" r:id="rId1"/></sheets>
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
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>h</t></is></c></row>"#,
    )
    .unwrap();
    for row in 2..=ROWS + 1 {
        write!(
            zip,
            r#"<row r="{row}"><c r="{column}{row}"><v>1</v></c></row>"#
        )
        .unwrap();
    }
    zip.write_all(b"</sheetData></worksheet>").unwrap();
    zip.finish().unwrap();
}
