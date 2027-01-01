#![cfg(target_os = "linux")]

#[path = "common/peak_resident.rs"]
mod peak_resident;

use peak_resident::peak_resident_bytes;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use iqleb_core::rich_content::pdf_to_docx;
use iqleb_core::ConversionCancellation;

const PAGES: u32 = 200;
const ENTRIES: u32 = 3000;

fn write_pdf(path: &Path) -> u64 {
    let mut file = BufWriter::new(File::create(path).unwrap());
    let names: String = (0..ENTRIES)
        .map(|index| format!("/F{index} 5 0 R "))
        .collect();
    let kids: String = (0..PAGES)
        .map(|index| format!("{} 0 R ", 10 + index))
        .collect();
    write!(
        file,
        "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n"
    )
    .unwrap();
    write!(
        file,
        "2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {PAGES} >>\nendobj\n"
    )
    .unwrap();
    write!(file, "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>\nendobj\n").unwrap();
    write!(file, "3 0 obj\n<< /Font << {names}>> >>\nendobj\n").unwrap();
    let content = "BT /F1 12 Tf 72 700 Td (x) Tj ET";
    for index in 0..PAGES {
        write!(
            file,
            "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << {names}>> >> /Contents {} 0 R >>\nendobj\n",
            10 + index,
            1000 + index
        )
        .unwrap();
        write!(
            file,
            "{} 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
            1000 + index,
            content.len()
        )
        .unwrap();
    }
    write!(file, "trailer\n<< /Size 2000 /Root 1 0 R >>\n%%EOF\n").unwrap();
    file.flush().unwrap();
    file.get_ref().metadata().unwrap().len()
}

#[test]
fn pages_with_their_own_large_font_dictionaries_do_not_keep_them_for_the_whole_document() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("own.pdf");
    let size = write_pdf(&input);
    let output = dir.path().join("own.docx");
    let before = peak_resident_bytes();

    pdf_to_docx(&input, &output, &ConversionCancellation::new()).unwrap();

    let grown = peak_resident_bytes() - before;
    assert!(
        grown < size * 5 / 2,
        "peak resident memory grew by {grown} bytes for a {size} byte file"
    );
}
