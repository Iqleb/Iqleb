use std::io::{Cursor, Read, Write};

use zip::write::{SimpleFileOptions, ZipWriter};
use zip::CompressionMethod;

use super::bytes::{entry_io_error, le_u16};
use super::directory::CFB_SIGNATURE;
use super::names::{reject_active_or_nested_content_for, validate_entry_name};
use super::reader::BoundedEntryReader;
use super::zip64::{parse_zip64_extra, ZIP64_EXTRA_ID};
use super::*;
use crate::document_security::{PackageLimits, WorkControl};

fn package(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let cursor = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(cursor);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, contents) in entries {
        writer.start_file(*name, options).expect("start ZIP entry");
        writer.write_all(contents).expect("write ZIP entry");
    }
    writer.finish().expect("finish ZIP writer").into_inner()
}

fn streamed_package(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new_stream(Vec::new());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, contents) in entries {
        writer
            .start_file(*name, options)
            .expect("start streamed entry");
        writer.write_all(contents).expect("write streamed entry");
    }
    writer
        .finish()
        .expect("finish streamed writer")
        .into_inner()
}

fn validate(bytes: &[u8], limits: ProcessingLimits) -> Result<PackageManifest, SafetyError> {
    validate_ooxml(&mut Cursor::new(bytes), &limits, &WorkControl::default())
}

#[test]
fn checked_package_streams_every_entry_and_validates_internal_relationships() {
    let bytes = package(&[
        ("[Content_Types].xml", b"<Types/>"),
        (
            "_rels/.rels",
            b"<Relationships><Relationship Id=\"rId1\" Type=\"urn:test\" Target=\"word/document.xml\"/></Relationships>",
        ),
        ("word/document.xml", b"<document><body>safe</body></document>"),
    ]);
    let manifest = validate(&bytes, ProcessingLimits::default()).expect("safe package");
    assert!(manifest.entries().contains("word/document.xml"));
    assert_eq!(manifest.xml_parts().len(), 3);
}

#[test]
fn only_the_docx_scan_defers_the_root_element_check() {
    let bytes = package(&[
        ("[Content_Types].xml", b"<Types/>"),
        (
            "_rels/.rels",
            b"<Relationships><Relationship Id=\"rId1\" Type=\"urn:test\" Target=\"word/document.xml\"/></Relationships>",
        ),
        ("word/document.xml", b"<document/>"),
        ("customXml/item1.xml", b"\x00\x01notxml"),
    ]);
    let error = validate(&bytes, ProcessingLimits::default()).expect_err("immediate root check");
    assert!(
        error.to_string().contains("no balanced root element"),
        "{error}"
    );
    validate_docx_ooxml(
        &mut Cursor::new(&bytes),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect("the DOCX scan defers the unreferenced entry");
}

#[test]
fn streamed_package_validates_every_data_descriptor_entry() {
    let bytes = streamed_package(&[
        ("[Content_Types].xml", b"<Types/>"),
        (
            "_rels/.rels",
            b"<Relationships><Relationship Id=\"rId1\" Type=\"urn:test\" Target=\"word/document.xml\"/></Relationships>",
        ),
        ("word/document.xml", b"<document><body>safe</body></document>"),
    ]);
    let mut archive = ZipArchive::new(Cursor::new(&bytes)).expect("streamed archive");
    for index in 0..archive.len() {
        let start = archive.by_index_raw(index).expect("entry").header_start() as usize;
        assert_eq!(le_u16(&bytes, start + 6) & 8, 8, "entry {index}");
    }
    let manifest = validate(&bytes, ProcessingLimits::default()).expect("streamed package");
    assert!(manifest.entries().contains("word/document.xml"));
    assert_eq!(manifest.xml_parts().len(), 3);
}

fn without_data_descriptors(mut bytes: Vec<u8>) -> Vec<u8> {
    while let Some(start) = bytes.windows(4).position(|window| window == b"PK\x07\x08") {
        bytes.drain(start..start + 16);
        let eocd = bytes
            .windows(4)
            .rposition(|window| window == b"PK\x05\x06")
            .expect("end of central directory");
        let offset = u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().unwrap()) - 16;
        bytes[eocd + 16..eocd + 20].copy_from_slice(&offset.to_le_bytes());
    }
    bytes
}

#[test]
fn streamed_entries_without_a_data_descriptor_validate() {
    let seekable = package(&[(
        "word/document.xml",
        b"<document><body>safe</body></document>",
    )]);
    let mut source = ZipArchive::new(Cursor::new(seekable)).expect("seekable archive");
    let mut writer = ZipWriter::new_stream(Vec::new());
    writer
        .add_directory("word/", SimpleFileOptions::default())
        .expect("add streamed directory");
    writer
        .raw_copy_file(source.by_index_raw(0).expect("seekable entry"))
        .expect("raw-copy streamed entry");
    let bytes = without_data_descriptors(
        writer
            .finish()
            .expect("finish streamed writer")
            .into_inner(),
    );
    assert!(!bytes.windows(4).any(|window| window == b"PK\x07\x08"));
    let mut archive = ZipArchive::new(Cursor::new(&bytes)).expect("streamed archive");
    let start = archive.by_index_raw(1).expect("file entry").header_start() as usize;
    assert_eq!(le_u16(&bytes, start + 6) & 8, 8);
    validate(&bytes, ProcessingLimits::default()).expect("streamed entries");
}

#[test]
fn streamed_entries_keep_their_local_flag_and_crc_checks() {
    let bytes = streamed_package(&[("body.bin", b"streamed")]);
    let data = bytes
        .windows(8)
        .position(|window| window == b"streamed")
        .expect("stored data");
    for (offset, stage) in [(6, "zip-preflight"), (data, "zip-stream")] {
        let mut patched = bytes.clone();
        patched[offset] ^= 8;
        let error = validate(&patched, ProcessingLimits::default())
            .expect_err("a streamed entry cannot disagree with the central directory");
        assert_eq!(
            (error.code(), error.stage()),
            (SafetyCode::Malformed, stage),
            "byte {offset}"
        );
    }
}

#[test]
fn password_protected_cfb_container_is_refused_as_encrypted() {
    let mut bytes = vec![0u8; 512];
    bytes[..8].copy_from_slice(&CFB_SIGNATURE);
    let error = validate(&bytes, ProcessingLimits::default()).expect_err("CFB container");
    assert_eq!(
        (error.code(), error.stage()),
        (SafetyCode::Encrypted, "zip-preflight")
    );

    let mut damaged = package(&[("a.bin", b"a")]);
    let len = damaged.len();
    damaged.truncate(len - 4);
    assert_eq!(
        validate(&damaged, ProcessingLimits::default())
            .expect_err("damaged ZIP")
            .code(),
        SafetyCode::Malformed
    );
}

#[test]
fn package_limits_and_malformed_archives_fail_closed() {
    let bytes = package(&[("a.bin", b"a"), ("b.bin", b"b")]);
    let mut limits = ProcessingLimits::default();
    limits.package.max_entries = 1;
    assert_eq!(
        validate(&bytes, limits)
            .expect_err("entry count must be bounded")
            .code(),
        SafetyCode::LimitExceeded
    );

    let bytes = package(&[("body.bin", b"four")]);
    let mut limits = ProcessingLimits::default();
    limits.package.max_entry_bytes = 3;
    assert_eq!(
        validate(&bytes, limits)
            .expect_err("declared entry size must be bounded")
            .code(),
        SafetyCode::LimitExceeded
    );
    assert_eq!(
        validate(b"not a ZIP", ProcessingLimits::default())
            .expect_err("non-ZIP input is malformed at this strict boundary")
            .code(),
        SafetyCode::Malformed
    );
}

#[test]
fn local_central_disagreement_and_unsafe_names_are_refused() {
    let bytes = package(&[("body.bin", b"body")]);
    for offset in [8, 14, 18, 22] {
        let mut patched = bytes.clone();
        patched[offset] ^= 8;
        assert_eq!(
            validate(&patched, ProcessingLimits::default())
                .expect_err("local method, CRC, and sizes cannot disagree")
                .code(),
            SafetyCode::Malformed,
            "local header byte {offset}"
        );
    }

    let limits = PackageLimits::default();
    for name in [
        "../escape.xml",
        "/root.xml",
        "C:/root.xml",
        "word\\body.xml",
        "word//body.xml",
    ] {
        assert_eq!(
            validate_entry_name(name, &limits)
                .expect_err("unsafe ZIP path must fail")
                .code(),
            SafetyCode::UnsafePath
        );
    }
    for name in [
        "word/vbaProject.bin",
        "word/activeX/control.bin",
        "word/embeddings/oleObject1.bin",
        "word/embeddings/book.xlsm",
    ] {
        assert!(
            reject_active_or_nested_content_for(name, false).is_err(),
            "{name}"
        );
    }
}

#[test]
fn zip64_extra_fields_and_actual_reader_ceiling_are_checked() {
    let mut extra = Vec::new();
    extra.extend_from_slice(&ZIP64_EXTRA_ID.to_le_bytes());
    extra.extend_from_slice(&16u16.to_le_bytes());
    extra.extend_from_slice(&7u64.to_le_bytes());
    extra.extend_from_slice(&3u64.to_le_bytes());
    let values = parse_zip64_extra(&extra, true, true, false, false).expect("valid ZIP64 data");
    assert_eq!(values.uncompressed_size, Some(7));
    assert_eq!(values.compressed_size, Some(3));
    assert!(parse_zip64_extra(&[], true, false, false, false).is_err());

    let control = WorkControl::default();
    let mut package_bytes = 0;
    let mut reader = BoundedEntryReader::new(
        Cursor::new(b"abc"),
        "body.bin",
        2,
        2,
        &mut package_bytes,
        &control,
    );
    let mut output = Vec::new();
    let error = reader
        .read_to_end(&mut output)
        .expect_err("third byte must exceed limit");
    assert_eq!(entry_io_error(error).code(), SafetyCode::LimitExceeded);
}

#[test]
fn epub_validation_accepts_scripts_and_xhtml_doctypes_that_ooxml_refuses() {
    let bytes = package(&[
        ("mimetype", b"application/epub+zip"),
        (
            "OEBPS/ch.xhtml",
            b"<?xml version=\"1.0\"?><!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \"x.dtd\"><html>&nbsp;</html>",
        ),
        ("OEBPS/behaviour.js", b"alert(1)"),
        ("__MACOSX/OEBPS/._ch.xhtml", b"\x00\x05\x16\x07"),
    ]);
    let manifest = validate_epub(
        &mut Cursor::new(bytes.clone()),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect("EPUB package is accepted");
    assert!(manifest.entries().contains("OEBPS/behaviour.js"));
    assert!(validate(&bytes, ProcessingLimits::default()).is_err());
}

#[test]
fn epub_validation_still_refuses_executables_and_unsafe_names() {
    for name in ["OEBPS/run.exe", "OEBPS/../x.xhtml", "/abs.xhtml"] {
        let bytes = package(&[(name, b"x")]);
        let error = validate_epub(
            &mut Cursor::new(bytes.clone()),
            &ProcessingLimits::default(),
            &WorkControl::default(),
        )
        .expect_err("refused");
        assert!(
            matches!(
                error.code(),
                SafetyCode::ActiveContent | SafetyCode::UnsafePath
            ),
            "{name}"
        );
    }
}
