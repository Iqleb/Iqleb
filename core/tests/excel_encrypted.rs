use crate::common::xls_book::named_container;
use crate::excel_legacy_container::{bof, bound_sheet, dimensions, record};
use crate::xls_formula_string_continue::label;
use iqleb_core::{convert, inspect, sheet_names, ConvertOptions, IqlebError, OutputFormat};
use std::io::Write;
use std::path::{Path, PathBuf};

const FILEPASS: u16 = 0x002F;
const WRITE_PROTECT: u16 = 0x0086;
const MANIFEST: &str = "META-INF/manifest.xml";
const WORDING: &str = "password-protected";

fn number(row: u16, column: u16, value: f64) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend(row.to_le_bytes());
    body.extend(column.to_le_bytes());
    body.extend(0u16.to_le_bytes());
    body.extend(value.to_le_bytes());
    record(0x0203, &body)
}

fn workbook_stream(globals: &[Vec<u8>], sheet: &[Vec<u8>]) -> Vec<u8> {
    let name = "Data";
    let globals_length: usize = bof(5).len()
        + globals.iter().map(Vec::len).sum::<usize>()
        + bound_sheet(0, name).len()
        + record(0x000A, &[]).len();
    let mut stream = bof(5);
    for item in globals {
        stream.extend(item);
    }
    stream.extend(bound_sheet(globals_length, name));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(0x0010));
    for item in sheet {
        stream.extend(item);
    }
    stream.extend(record(0x000A, &[]));
    stream.resize(stream.len().max(4096), 0);
    stream
}

fn write_xls(dir: &Path, globals: &[Vec<u8>], sheet: &[Vec<u8>]) -> PathBuf {
    let path = dir.join("book.xls");
    std::fs::write(
        &path,
        named_container("Workbook", &workbook_stream(globals, sheet)),
    )
    .unwrap();
    path
}

fn filepass() -> Vec<u8> {
    record(FILEPASS, &[0x01; 54])
}

fn encrypted_sheet() -> Vec<Vec<u8>> {
    vec![dimensions(u32::MAX - 1, 255), number(0, 0, 1.5)]
}

fn manifest(entries: &[(&str, bool)]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\">\n",
    );
    for (name, encrypted) in entries {
        xml.push_str(&format!(
            " <manifest:file-entry manifest:full-path=\"{name}\" manifest:media-type=\"text/xml\">"
        ));
        if *encrypted {
            xml.push_str("<manifest:encryption-data manifest:checksum-type=\"SHA1/1K\" manifest:checksum=\"AAAA\"><manifest:algorithm manifest:algorithm-name=\"http://www.w3.org/2001/04/xmlenc#aes256-cbc\" manifest:initialisation-vector=\"AAAA\"/></manifest:encryption-data>");
        }
        xml.push_str("</manifest:file-entry>\n");
    }
    xml.push_str("</manifest:manifest>");
    xml
}

fn rewrite_ods(dir: &Path, manifest_xml: &str, content: Option<&[u8]>) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/people.ods");
    let mut archive = zip::ZipArchive::new(std::fs::File::open(source).unwrap()).unwrap();
    let path = dir.join("book.ods");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        if entry.is_dir() {
            continue;
        }
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        let bytes = match (name.as_str(), content) {
            (MANIFEST, _) => manifest_xml.as_bytes().to_vec(),
            ("content.xml", Some(garbage)) => garbage.to_vec(),
            _ => bytes,
        };
        writer
            .start_file(&name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap();
    path
}

fn csv_of(book: &Path) -> Result<String, IqlebError> {
    let output = book.with_extension("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(book, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).unwrap())
}

fn assert_refused_as_encrypted(error: IqlebError, book: &Path) {
    assert_eq!(error.kind(), "document-refused", "{error}");
    let text = error.to_string().replace(&*book.to_string_lossy(), "");
    assert!(text.contains("(encrypted at "), "{text}");
    assert!(text.contains(WORDING), "{text}");
    for forbidden in ["memory", "utf-8", "Xls error", "Cfb", "\u{0}", "cells"] {
        assert!(!text.contains(forbidden), "{forbidden}: {text}");
    }
}

fn assert_every_entry_point_refuses(book: &Path) {
    assert_refused_as_encrypted(csv_of(book).expect_err("convert"), book);
    assert_refused_as_encrypted(inspect(book, None).expect_err("inspect"), book);
    assert_refused_as_encrypted(sheet_names(book).expect_err("list sheets"), book);
}

#[test]
fn an_xls_with_filepass_after_bof_is_refused_as_password_protected() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xls(dir.path(), &[filepass()], &encrypted_sheet());
    assert_every_entry_point_refuses(&book);
}

#[test]
fn an_xls_with_write_protect_before_filepass_is_refused_as_password_protected() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xls(
        dir.path(),
        &[record(WRITE_PROTECT, &[]), filepass()],
        &encrypted_sheet(),
    );
    assert_every_entry_point_refuses(&book);
}

#[test]
fn a_selected_sheet_of_an_encrypted_xls_is_refused_as_password_protected() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xls(dir.path(), &[filepass()], &encrypted_sheet());
    let selector = iqleb_core::SheetSelector::All;
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(selector),
        ..Default::default()
    };
    let error =
        convert(&book, &book.with_extension("out.csv"), &options, |_| {}).expect_err("all sheets");
    assert_refused_as_encrypted(error, &book);
}

#[test]
fn an_xls_whose_cells_contain_the_filepass_bytes_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = vec![
        dimensions(2, 2),
        label(0, 0, "/"),
        label(0, 1, "b"),
        number(1, 0, 1.5),
        number(1, 1, 2.5),
    ];
    let book = write_xls(dir.path(), &[], &sheet);
    let csv = csv_of(&book).expect("a plain workbook converts");
    assert!(csv.starts_with("/,b\n1.5,2.5"), "{csv}");
}

#[test]
fn an_encrypted_office_package_is_refused_as_password_protected_whatever_its_extension() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["locked.xlsx", "locked.xls", "locked.ods", "locked.xlsb"] {
        let path = dir.path().join(name);
        std::fs::write(&path, named_container("EncryptedPackage", &[7u8; 4096])).unwrap();
        assert_every_entry_point_refuses(&path);
    }
}

#[test]
fn an_ods_whose_content_is_encrypted_is_refused_as_password_protected() {
    let dir = tempfile::Builder::new().prefix("Cfb").tempdir().unwrap();
    let xml = manifest(&[("/", false), ("content.xml", true), ("styles.xml", false)]);
    let book = rewrite_ods(
        dir.path(),
        &xml,
        Some(&[0x8F, 0x02, 0xC3, 0x28, 0xFF, 0xFE]),
    );
    assert_every_entry_point_refuses(&book);
}

#[test]
fn an_ods_encrypting_only_a_picture_is_not_refused_by_the_content_check() {
    let dir = tempfile::tempdir().unwrap();
    let xml = manifest(&[
        ("/", false),
        ("content.xml", false),
        ("Pictures/logo.png", true),
    ]);
    let book = rewrite_ods(dir.path(), &xml, None);
    let error = csv_of(&book).map(drop).err();
    assert!(
        error
            .as_ref()
            .is_none_or(|error| error.kind() != "document-refused"),
        "{error:?}"
    );
}
