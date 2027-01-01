use iqleb_core::OutputFormat;

use super::support::{grid_content, to_format, to_xlsx, write_grid_pdf, write_pages};

const ALIGNED: [&[&str]; 3] = [&["A", "B"], &["C", "D"], &["E", "F"]];

fn ruled_page() -> String {
    let mut content = String::new();
    for y in [712, 694, 676, 658] {
        content.push_str(&format!("0.5 w 66 {y} m 306 {y} l S "));
    }
    for x in [66, 186, 306] {
        content.push_str(&format!("0.5 w {x} 712 m {x} 658 l S "));
    }
    content.push_str("BT /F1 10 Tf ");
    for (x, y, text) in [
        (72, 700, "Name"),
        (222, 700, "Qty"),
        (95, 682, "Widget"),
        (192, 682, "2"),
        (72, 664, "Gadget"),
        (250, 664, "17"),
    ] {
        content.push_str(&format!("1 0 0 1 {x} {y} Tm ({text}) Tj "));
    }
    content + "ET"
}

#[test]
fn a_table_read_from_ruling_lines_is_not_described_as_found_from_alignment() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("bordered.pdf");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/pdf/interop-libreoffice-table-beside-text.pdf"
        ),
        &input,
    )
    .unwrap();
    let (report, _) = to_format(&input, OutputFormat::Csv, None);
    assert_eq!(
        report.expect("csv converts").notes[0],
        "Wrote 1 table(s) from ruling lines, cells as the extracted text: p1-t1 (3 rows, 2 columns, left to right, high confidence)."
    );
}

#[test]
fn a_table_read_from_alignment_keeps_its_note() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_grid_pdf(&directory, "aligned.pdf", &ALIGNED);
    let (report, _) = to_format(&input, OutputFormat::Csv, None);
    assert_eq!(
        report.expect("csv converts").notes[0],
        "Wrote 1 table(s) from alignment alone, cells as the extracted text: p1-t1 (3 rows, 2 columns, left to right, high confidence)."
    );
}

#[test]
fn a_workbook_of_ruled_and_aligned_tables_names_the_ruled_ones() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_pages(
        &directory,
        "mixed.pdf",
        "",
        &[grid_content(&ALIGNED), ruled_page()],
    );
    let (report, _) = to_xlsx(&input);
    assert_eq!(
        report.expect("xlsx converts").notes[0],
        "Wrote 2 table(s) from alignment and ruling lines, cells as the extracted text: p1-t1 (3 rows, 2 columns, left to right, high confidence); p2-t1 (3 rows, 2 columns, left to right, high confidence, from ruling lines)."
    );
}
