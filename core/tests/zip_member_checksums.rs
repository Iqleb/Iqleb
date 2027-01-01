use crate::common::error_fields::{refuse, tag_text as tag};
use crate::common::options::options_for;
use crate::common::packages::wrong_crc;
use iqleb_core::{convert, OutputFormat};
use std::io::Cursor;
use std::path::Path;

fn write_via_convert(dir: &Path, source: (&str, &str), target: &str, to: OutputFormat) -> Vec<u8> {
    let input = dir.join(source.0);
    std::fs::write(&input, source.1).unwrap();
    let output = dir.join(target);
    convert(&input, &output, &options_for(to), |_| {}).unwrap();
    std::fs::read(output).unwrap()
}

fn members(bytes: &[u8]) -> Vec<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|index| {
            archive
                .by_index_raw(index)
                .unwrap()
                .name()
                .unwrap()
                .into_owned()
        })
        .collect()
}

#[test]
fn a_wrong_checksum_on_an_ods_member_the_reader_opens_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let ods = write_via_convert(
        dir.path(),
        ("t.csv", "a,b\n1,2024-01-01\n2,2024-01-02\n"),
        "t.ods",
        OutputFormat::Ods,
    );
    for member in ["mimetype", "content.xml"] {
        let error = refuse(
            dir.path(),
            "bad.ods",
            &wrong_crc(&ods, member),
            OutputFormat::Csv,
        );
        assert_eq!(error.kind(), "invalid-data", "{member}: {error}");
        assert_eq!(tag(&error), "excel-undecodable", "{member}: {error}");
    }
}

#[test]
fn a_wrong_checksum_on_any_docx_member_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let docx = write_via_convert(
        dir.path(),
        ("t.md", "# Title\n\nSome text\n\n- one\n- two\n"),
        "t.docx",
        OutputFormat::Docx,
    );
    let names = members(&docx);
    assert!(names.len() >= 8, "{names:?}");
    for member in names {
        let error = refuse(
            dir.path(),
            "bad.docx",
            &wrong_crc(&docx, &member),
            OutputFormat::Markdown,
        );
        assert_eq!(error.kind(), "document-refused", "{member}: {error}");
    }
}
