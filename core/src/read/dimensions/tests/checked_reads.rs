use super::*;

fn archive_with(entry: &str, body: &[u8]) -> zip::ZipArchive<std::io::Cursor<Vec<u8>>> {
    use std::io::Write;

    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file(entry, opts).unwrap();
    zip.write_all(body).unwrap();
    zip::ZipArchive::new(zip.finish().unwrap()).unwrap()
}

#[test]
fn a_checked_read_returns_an_absent_part_as_none_not_an_error() {
    let mut archive = archive_with("xl/workbook.xml", b"<workbook/>");
    let absent =
        read_entry_checked(&mut archive, Path::new("book.xlsx"), "xl/styles.xml", 1024).unwrap();
    assert_eq!(absent, None);
}

#[test]
fn a_checked_read_returns_a_present_part_in_full() {
    let mut archive = archive_with("xl/workbook.xml", b"<workbook/>");
    let present = read_entry_checked(
        &mut archive,
        Path::new("book.xlsx"),
        "xl/workbook.xml",
        1024,
    )
    .unwrap();
    assert_eq!(present.as_deref(), Some("<workbook/>"));
}

#[test]
fn a_checked_read_refuses_an_over_limit_part_instead_of_truncating_it() {
    let body = b"<workbook><workbookPr date1904=\"1\"/></workbook>";
    let mut archive = archive_with("xl/workbook.xml", body);
    let err = read_entry_checked(
        &mut archive,
        Path::new("book.xlsx"),
        "xl/workbook.xml",
        body.len() as u64 - 1,
    )
    .expect_err("a part larger than the ceiling must not be silently truncated");
    let message = err.to_string();
    assert!(message.contains("book.xlsx"), "{message}");
    assert!(message.contains("xl/workbook.xml"), "{message}");
}

#[test]
fn a_checked_read_reports_an_unreadable_part_with_its_original_cause() {
    let mut bytes = archive_with("xl/workbook.xml", b"<workbook/>")
        .into_inner()
        .into_inner();
    let (start, len) = {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
        let entry = archive.by_name("xl/workbook.xml").unwrap();
        (
            entry.data_start().unwrap() as usize,
            entry.compressed_size() as usize,
        )
    };
    for byte in bytes[start..start + len].iter_mut() {
        *byte = 0xFF;
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let err = read_entry_checked(
        &mut archive,
        Path::new("book.xlsx"),
        "xl/workbook.xml",
        1024,
    )
    .expect_err("an unreadable part must not be reported as absent");
    let message = err.to_string();
    assert!(message.contains("book.xlsx"), "{message}");
    assert!(message.contains("xl/workbook.xml"), "{message}");
}
