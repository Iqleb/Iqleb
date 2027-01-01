use super::xlsx_damage_tags::xlsx_bytes;
use crate::common::error_fields::field_text as field;
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, IqlebError, OutputFormat};
use std::fs;
use std::io::Cursor;
use std::path::Path;
use zip::CompressionMethod;

const PARTS: [&str; 4] = [
    "_rels/.rels",
    "xl/workbook.xml",
    "xl/worksheets/sheet1.xml",
    "xl/sharedStrings.xml",
];
const CENTRAL_FLAGS: usize = 8;
const CENTRAL_METHOD: usize = 10;
const CENTRAL_CRC: usize = 16;
const LOCAL_FLAGS: usize = 6;
const LOCAL_METHOD: usize = 8;

fn headers(bytes: &[u8], part: &str) -> (usize, usize) {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("package");
    let entry = archive.by_name(part).expect("part");
    (
        entry.central_header_start() as usize,
        entry.header_start() as usize,
    )
}

fn refusals(directory: &Path, name: &str, bytes: &[u8]) -> Vec<IqlebError> {
    let input = directory.join(name);
    fs::write(&input, bytes).expect("write package");
    let options = options_for(OutputFormat::Csv);
    [
        convert(&input, &directory.join("out.csv"), &options, |_| {}).err(),
        inspect(&input, None).err(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn outcome(error: &IqlebError) -> String {
    format!("{} {}", error.kind(), field(error, "detailTag"))
}

fn central_flips() -> Vec<(&'static str, usize)> {
    vec![
        ("flags", CENTRAL_FLAGS),
        ("method low", CENTRAL_METHOD),
        ("method high", CENTRAL_METHOD + 1),
        ("crc", CENTRAL_CRC),
    ]
}

#[test]
fn a_central_record_that_disagrees_with_its_local_header_is_a_damaged_package() {
    let directory = tempfile::tempdir().expect("scratch directory");
    let mut offenders = Vec::new();
    for method in [CompressionMethod::Deflated, CompressionMethod::Stored] {
        let original = xlsx_bytes(method);
        for part in PARTS {
            let (central, _) = headers(&original, part);
            for (label, offset) in central_flips() {
                let mut flipped = original.clone();
                flipped[central + offset] ^= 0xff;
                let errors = refusals(
                    directory.path(),
                    "compression method not supported.xlsx",
                    &flipped,
                );
                for error in errors {
                    if outcome(&error) != "invalid-data excel-undecodable" {
                        offenders.push(format!(
                            "{method:?} {part} {label}: {} {error}",
                            outcome(&error)
                        ));
                    }
                }
            }
        }
    }
    assert!(offenders.is_empty(), "{}", offenders.join("\n"));
}

fn agreeing(part: &str, local_offset: usize, central_offset: usize, value: u16) -> Vec<u8> {
    let mut bytes = xlsx_bytes(CompressionMethod::Deflated);
    let (central, local) = headers(&bytes, part);
    for at in [local + local_offset, central + central_offset] {
        let old = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let new = if local_offset == LOCAL_FLAGS {
            old | value
        } else {
            value
        };
        bytes[at..at + 2].copy_from_slice(&new.to_le_bytes());
    }
    bytes
}

#[test]
fn headers_that_agree_on_an_unsupported_feature_keep_the_library_text() {
    let directory = tempfile::tempdir().expect("scratch directory");
    for (label, bytes, text) in [
        (
            "method",
            agreeing("xl/workbook.xml", LOCAL_METHOD, CENTRAL_METHOD, 97),
            "compression method not supported: 97",
        ),
        (
            "method with a differing name-encoding flag",
            {
                let (central, _) =
                    headers(&xlsx_bytes(CompressionMethod::Deflated), "xl/workbook.xml");
                let mut bytes = agreeing("xl/workbook.xml", LOCAL_METHOD, CENTRAL_METHOD, 97);
                bytes[central + CENTRAL_FLAGS + 1] ^= 0x08;
                bytes
            },
            "compression method not supported: 97",
        ),
        (
            "password",
            agreeing("xl/workbook.xml", LOCAL_FLAGS, CENTRAL_FLAGS, 1),
            "Password required to decrypt file",
        ),
    ] {
        for name in ["damaged.xlsx", "the package has no xl workbook part.xlsx"] {
            for error in refusals(directory.path(), name, &bytes) {
                assert_eq!(
                    outcome(&error),
                    "read-failed foreign",
                    "{label} {name}: {error}"
                );
                assert!(error.to_string().contains(text), "{label} {name}: {error}");
            }
        }
    }
}

#[test]
fn a_valid_package_with_trailing_bytes_still_converts() {
    let directory = tempfile::tempdir().expect("scratch directory");
    let mut bytes = xlsx_bytes(CompressionMethod::Deflated);
    bytes.extend_from_slice(b"compression method not supported");
    assert!(refusals(directory.path(), "trailing.xlsx", &bytes).is_empty());
}

#[test]
fn an_operating_system_read_error_keeps_its_wording() {
    let directory = tempfile::tempdir().expect("scratch directory");
    let input = directory.path().join("folder.xlsx");
    fs::create_dir(&input).expect("make a directory named like a workbook");
    let options = options_for(OutputFormat::Csv);
    let error = convert(&input, &directory.path().join("out.csv"), &options, |_| {})
        .expect_err("a directory is not readable as a file");
    assert_ne!(error.kind(), "invalid-data", "{error}");
    assert!(!error.to_string().contains("damaged"), "{error}");
}
