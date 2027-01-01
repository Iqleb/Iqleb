use super::damaged::in_our_words;
use crate::{Detail, IqlebError};
use std::path::Path;

fn refused(path: &str, text: &str) -> IqlebError {
    in_our_words(Path::new(path), IqlebError::read(Path::new("staged"), text))
}

#[test]
fn library_text_becomes_the_undecodable_sentence_under_the_package_name() {
    for (path, name) in [
        ("a.xlsx", "an Excel (.xlsx) workbook"),
        ("a.ods", "an OpenDocument (.ods) spreadsheet"),
        ("a.bin", "an Excel or ODS workbook"),
    ] {
        let error = refused(path, "Ods error: Parse float error: invalid float literal");
        let IqlebError::InvalidData {
            path: shown,
            expected,
            detail,
        } = error
        else {
            panic!("{path}");
        };
        assert_eq!(shown, path);
        assert_eq!(expected.to_string(), name);
        assert_eq!(detail.tag(), Some("excel-undecodable"));
    }
}

#[test]
fn every_library_marker_is_mapped() {
    for text in [
        "I/O error: corrupt deflate stream",
        "xl/workbook.xml: Invalid checksum",
        "I/O error: File is larger than its declared uncompressed size",
        "cannot decode input using UTF-8: invalid utf-8 sequence of 1 bytes from index 8",
        "Xlsx error: Xml error: I/O error: x",
        "Xlsx error: Xml attribute error: position 1: attribute key must be directly followed by `=` or space",
        "Xlsx error: Worksheet 'Sheet' not found",
        "Xlsx error: Unrecognized sheet:type: xl/",
        "Ods error: 'mimetype' file not found in archive",
        "ill-formed document: expected `</v>`",
        "content.xml: invalid Zip archive: Invalid local file header",
        "xl/os error workbook.xml: I/O error: corrupt deflate stream",
    ] {
        let error = refused("a.xlsx", text);
        assert!(
            matches!(&error, IqlebError::InvalidData { detail, .. } if detail.tag() == Some("excel-undecodable")),
            "{text}: {error}"
        );
    }
}

#[test]
fn an_operating_system_failure_and_our_own_limits_keep_their_wording() {
    for text in [
        "Xlsx error: I/O error: Input/output error (os error 5)",
        "Xlsx error: Xml error: I/O error: Input/output error (os error 5)",
        "xl/workbook.xml: Invalid checksum after Input/output error (os error 5)",
        "unsupported Zip archive: Password required to decrypt file",
        "content.xml: compression method not supported: 12",
        "shared string index 5 is out of range (sheet 'Zip archive', cell A1)",
        "sheet 'Invalid checksum' cell A1: truncated sheet XML",
        "worksheet part 'Invalid checksum' not found in archive",
        "sheet 'a' Xml error 'b' is odd: could not parse cell coordinate in sheet XML",
        "one sheet cell exceeds the limit of 100 bytes of XML",
        "shared string index 5 is out of range (sheet 'it's Xml error', cell A1)",
        "shared string index 5 does not point at an <si> element (sheet 'it's Xml error', cell A1)",
        "worksheet part 'it's Xml error' not found in archive",
        "sheet 'it's Xml error' cell A1: truncated sheet XML",
        "sheet 'it's Xml error' cell A1: could not parse cell coordinate in sheet XML",
        "truncated sheet XML",
        "could not parse cell coordinate in sheet XML",
        "worksheet part 'x' not found in archive",
        "Xlsx error: File not found 'xl/workbook.xml'",
        "Xlsb error: I/O error: truncated row record",
        "Ods error: Unexpected node in table:named-expressions",
        "unexpected end of file",
        "sheet 'Xml error' is not readable",
        "xl/styles.xml declared size (4278191131 bytes) exceeds limit of 16777216 bytes",
    ] {
        let error = refused("a.xlsx", text);
        assert!(
            matches!(&error, IqlebError::ReadFailed { detail: Detail::Foreign(kept), .. } if kept == text),
            "{text}: {error}"
        );
    }
}

#[test]
fn an_error_that_is_not_a_read_failure_passes_through() {
    let error = in_our_words(
        Path::new("a.xlsx"),
        IqlebError::SheetIndexOutOfRange { index: 0, count: 0 },
    );
    assert!(matches!(error, IqlebError::SheetIndexOutOfRange { .. }));
}

fn package_whose_central_method_disagrees(directory: &Path) -> std::path::PathBuf {
    use std::io::{Cursor, Write};
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file("xl/workbook.xml", zip::write::SimpleFileOptions::default())
        .expect("start part");
    writer.write_all(b"<workbook/>").expect("write part");
    let mut bytes = writer.finish().expect("finish package").into_inner();
    let central = bytes
        .windows(4)
        .position(|window| window == b"PK\x01\x02")
        .expect("central record");
    bytes[central + 10] ^= 0xff;
    let path = directory.join("disagreeing.xlsx");
    std::fs::write(&path, bytes).expect("write package");
    path
}

#[test]
fn an_operating_system_failure_on_a_package_whose_headers_disagree_keeps_its_wording() {
    let directory = tempfile::tempdir().expect("scratch directory");
    let path = package_whose_central_method_disagrees(directory.path());
    let read = |text: &str| in_our_words(&path, IqlebError::read(Path::new("staged"), text));
    assert!(matches!(
        read("compression method not supported: 255"),
        IqlebError::InvalidData { .. }
    ));
    let text = "Xlsx error: I/O error: Input/output error (os error 5)";
    let error = read(text);
    assert!(
        matches!(&error, IqlebError::ReadFailed { detail: Detail::Foreign(kept), .. } if kept == text),
        "{error}"
    );
}

fn walked(reader: impl std::io::BufRead) -> IqlebError {
    super::sax::walk_sheet(
        reader,
        "xl/worksheets/sheet1.xml",
        &[],
        &super::shared_strings::SharedStrings::empty(),
        false,
        super::sax::RowBound::UNBOUNDED,
        |_| Ok(()),
    )
    .map(drop)
    .unwrap_err()
}

#[test]
fn ill_formed_sheet_xml_named_by_the_workbook_path_is_the_undecodable_sentence() {
    let error = walked(&b"<worksheet><sheetData></worksheet>"[..]);
    let error = super::cells::with_workbook_path(error, Path::new("book.xlsx"));
    assert!(
        matches!(&error, IqlebError::InvalidData { path, detail, .. } if path == "book.xlsx" && detail.tag() == Some("excel-undecodable")),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn an_operating_system_failure_under_the_sheet_xml_reader_keeps_its_wording() {
    let directory = tempfile::tempdir().expect("scratch directory");
    let unreadable = std::fs::File::open(directory.path()).expect("open directory");
    let error = walked(std::io::BufReader::new(unreadable));
    assert!(
        matches!(&error, IqlebError::ReadFailed { detail: Detail::Foreign(text), .. } if super::damaged::is_operating_system_error(text)),
        "{error}"
    );
    let error = super::cells::with_workbook_path(error, Path::new("book.xlsx"));
    assert!(
        matches!(&error, IqlebError::ReadFailed { path, detail: Detail::Foreign(text) } if path == "book.xlsx" && super::damaged::is_operating_system_error(text)),
        "{error}"
    );
}
