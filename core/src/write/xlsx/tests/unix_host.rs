use super::super::{rename_application, APP_PART};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, System, ZipArchive, ZipWriter};

const ZIP64_END: &[u8] = b"PK\x06\x06";

fn copied_from_a_dos_scratch(sheets: usize) -> Vec<u8> {
    let mut scratch = tempfile::tempfile().unwrap();
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .unix_permissions(0o600)
        .system(System::Dos);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for sheet in 0..sheets {
        zip.start_file(format!("xl/worksheets/sheet{sheet}.xml"), options)
            .unwrap();
    }
    zip.start_file(APP_PART, options).unwrap();
    zip.write_all(b"<Properties/>").unwrap();
    scratch
        .write_all(&zip.finish().unwrap().into_inner())
        .unwrap();
    let mut out = Cursor::new(Vec::new());
    rename_application(&scratch, &mut out).unwrap();
    out.into_inner()
}

fn assert_every_part_reads_as_written_on_unix(package: &[u8], parts: usize) {
    let mut zip = ZipArchive::new(Cursor::new(package)).unwrap();
    assert_eq!(zip.len(), parts);
    for index in 0..parts {
        let part = zip.by_index_raw(index).unwrap();
        let host = package[part.central_header_start() as usize + 5];
        assert_eq!(host, 3, "part {index}");
        assert_eq!(part.unix_mode().unwrap() & 0o777, 0o600, "part {index}");
    }
}

#[test]
fn parts_packed_on_a_dos_host_are_copied_as_unix_parts() {
    let package = copied_from_a_dos_scratch(3);
    assert!(!package.windows(4).any(|w| w == ZIP64_END));
    assert_every_part_reads_as_written_on_unix(&package, 4);
}

#[test]
fn a_package_with_a_zip64_end_record_is_copied_as_unix_parts() {
    let package = copied_from_a_dos_scratch(65_536);
    assert!(package.windows(4).any(|w| w == ZIP64_END));
    assert_every_part_reads_as_written_on_unix(&package, 65_537);
}
