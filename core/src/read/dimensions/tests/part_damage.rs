use super::*;
use crate::read::dimensions::relationships::{checked_workbook_part, related_parts};
use crate::read::dimensions::workbook::sheet_part;
use crate::read::dimensions::{all_sheet_parts, read_part, shared_sheet_part, PartFault};
use std::io::{Cursor, ErrorKind, Write};
use zip::result::ZipError;

const WORKBOOK: &str = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="A" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
const KIND: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn rels(extra: &str) -> String {
    format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{KIND}/worksheet" Target="worksheets/sheet1.xml"/>{extra}</Relationships>"#
    )
}

fn related(kind: &str, target: &str) -> String {
    rels(&format!(
        r#"<Relationship Id="rId9" Type="{KIND}/{kind}" Target="{target}"/>"#
    ))
}

fn package(parts: &[(&str, &str)]) -> Vec<u8> {
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in parts {
        zip.start_file(*name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn standard(rels_xml: &str) -> Vec<u8> {
    package(&[
        ("xl/workbook.xml", WORKBOOK),
        ("xl/_rels/workbook.xml.rels", rels_xml),
        ("xl/worksheets/sheet1.xml", "<worksheet/>"),
    ])
}

fn wrong_crc(mut bytes: Vec<u8>, member: &str) -> Vec<u8> {
    let name = member.as_bytes();
    let mut at = 0;
    while let Some(found) = bytes[at..].windows(4).position(|w| w == b"PK\x01\x02") {
        at += found;
        let length = u16::from_le_bytes([bytes[at + 28], bytes[at + 29]]) as usize;
        if &bytes[at + 46..at + 46 + length] == name {
            let local = u32::from_le_bytes(bytes[at + 42..at + 46].try_into().unwrap()) as usize;
            bytes[at + 16] ^= 0x5a;
            bytes[local + 14] ^= 0x5a;
            return bytes;
        }
        at += 4;
    }
    panic!("{member} is not in the package");
}

fn open(bytes: Vec<u8>) -> zip::ZipArchive<Cursor<Vec<u8>>> {
    zip::ZipArchive::new(Cursor::new(bytes)).unwrap()
}

fn is_damaged<T>(result: Result<T, PartFault>) -> bool {
    matches!(result, Err(PartFault::Damaged(_)))
}

fn on_disk(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn a_read_error_of_a_damaged_stream_is_damage_and_any_other_is_not() {
    for kind in [
        ErrorKind::InvalidData,
        ErrorKind::InvalidInput,
        ErrorKind::UnexpectedEof,
    ] {
        let fault = PartFault::of_read("p", &std::io::Error::from(kind));
        assert!(matches!(fault, PartFault::Damaged(_)), "{kind:?}");
    }
    for kind in [
        ErrorKind::NotFound,
        ErrorKind::PermissionDenied,
        ErrorKind::Other,
    ] {
        let fault = PartFault::of_read("p", &std::io::Error::from(kind));
        assert!(matches!(fault, PartFault::Refused(_)), "{kind:?}");
    }
}

#[cfg(unix)]
#[test]
fn an_operating_system_error_is_never_damage() {
    let invalid_argument = std::io::Error::from_raw_os_error(22);
    assert_eq!(invalid_argument.kind(), ErrorKind::InvalidInput);
    let fault = PartFault::of_read("xl/styles.xml", &invalid_argument);
    assert!(matches!(&fault, PartFault::Refused(text) if text.starts_with("xl/styles.xml: ")));
}

#[test]
fn a_zip_error_is_damage_only_when_the_archive_itself_is_unreadable() {
    assert!(matches!(
        PartFault::of_zip("p", &ZipError::InvalidArchive("x".into())),
        PartFault::Damaged(_)
    ));
    assert!(matches!(
        PartFault::of_zip("p", &ZipError::UnsupportedArchive("x")),
        PartFault::Damaged(_)
    ));
    assert!(matches!(
        PartFault::of_zip("p", &ZipError::Io(ErrorKind::UnexpectedEof.into())),
        PartFault::Damaged(_)
    ));
    assert!(matches!(
        PartFault::of_zip("p", &ZipError::Io(std::io::Error::from_raw_os_error(5))),
        PartFault::Refused(_)
    ));
    assert!(matches!(
        PartFault::of_zip("p", &ZipError::FileNotFound),
        PartFault::Refused(_)
    ));
}

#[test]
fn a_refused_fault_becomes_a_read_error_and_a_damaged_one_the_damaged_sentence() {
    let path = Path::new("book.xlsx");
    let refused = PartFault::Refused("xl/x.xml: broken".into()).into_error(path);
    assert_eq!(refused.kind(), "read-failed");
    let damaged = PartFault::Damaged(String::new()).into_error(path);
    assert_eq!(damaged.kind(), "invalid-data");
}

#[test]
fn read_part_returns_none_for_an_absent_or_empty_part() {
    let mut archive = open(package(&[("xl/empty.xml", ""), ("xl/full.xml", "<a/>")]));
    assert_eq!(read_part(&mut archive, "xl/absent.xml", 64).unwrap(), None);
    assert_eq!(read_part(&mut archive, "xl/empty.xml", 64).unwrap(), None);
    assert_eq!(
        read_part(&mut archive, "xl/full.xml", 64)
            .unwrap()
            .as_deref(),
        Some("<a/>")
    );
}

#[test]
fn read_part_accepts_a_part_of_exactly_the_limit_and_refuses_one_byte_more() {
    let mut archive = open(package(&[("xl/full.xml", "<abc/>")]));
    assert_eq!(
        read_part(&mut archive, "xl/full.xml", 6)
            .unwrap()
            .as_deref(),
        Some("<abc/>")
    );
    assert!(matches!(
        read_part(&mut archive, "xl/full.xml", 5),
        Err(PartFault::Over(text)) if text.contains("exceeds the metadata limit of 5 bytes")
    ));
}

#[test]
fn read_part_reads_a_part_whose_name_differs_only_in_case() {
    let mut archive = open(package(&[("XL/Full.xml", "<a/>")]));
    assert_eq!(
        read_part(&mut archive, "xl/full.xml", 64)
            .unwrap()
            .as_deref(),
        Some("<a/>")
    );
}

#[test]
fn read_part_refuses_a_wrong_checksum_as_damage() {
    let mut archive = open(wrong_crc(
        package(&[("xl/full.xml", "<a/>")]),
        "xl/full.xml",
    ));
    assert!(is_damaged(read_part(&mut archive, "xl/full.xml", 64)));
}

#[test]
fn the_package_relationships_part_is_checked_for_its_checksum() {
    let root =
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#;
    let mut intact = open(package(&[("_rels/.rels", root)]));
    assert_eq!(
        checked_workbook_part(&mut intact).unwrap(),
        "xl/workbook.xml"
    );
    let mut damaged = open(wrong_crc(package(&[("_rels/.rels", root)]), "_rels/.rels"));
    assert!(is_damaged(checked_workbook_part(&mut damaged)));
    let mut absent = open(package(&[("xl/workbook.xml", WORKBOOK)]));
    assert_eq!(
        checked_workbook_part(&mut absent).unwrap(),
        "xl/workbook.xml"
    );
}

#[test]
fn a_sheet_part_is_resolved_only_from_intact_workbook_and_relationship_parts() {
    let intact = standard(&rels(""));
    assert_eq!(
        sheet_part(&mut open(intact.clone()), "A").unwrap().unwrap(),
        "xl/worksheets/sheet1.xml"
    );
    assert_eq!(sheet_part(&mut open(intact.clone()), "B").unwrap(), None);
    for member in ["xl/workbook.xml", "xl/_rels/workbook.xml.rels"] {
        let mut archive = open(wrong_crc(intact.clone(), member));
        assert!(is_damaged(sheet_part(&mut archive, "A")), "{member}");
    }
    let mut no_rels = open(package(&[("xl/workbook.xml", WORKBOOK)]));
    assert_eq!(sheet_part(&mut no_rels, "A").unwrap(), None);
    let mut no_workbook = open(package(&[("xl/_rels/workbook.xml.rels", &rels(""))]));
    assert_eq!(sheet_part(&mut no_workbook, "A").unwrap(), None);
}

#[test]
fn a_sheet_part_lookup_through_the_shared_archive_refuses_a_damaged_part() {
    let intact = standard(&rels(""));
    for member in ["xl/workbook.xml", "xl/_rels/workbook.xml.rels"] {
        for shared in [false, true] {
            let (_dir, path) = on_disk(&wrong_crc(intact.clone(), member));
            if shared {
                crate::shared_archive::share_staged(&path);
            }
            let mut archive = crate::shared_archive::open(&path).unwrap();
            let error = shared_sheet_part(&path, &mut archive, "A").unwrap_err();
            assert_eq!(error.kind(), "invalid-data", "{member} shared={shared}");
            assert!(
                all_sheet_parts(&path).is_empty(),
                "{member} shared={shared}"
            );
        }
    }
    for shared in [false, true] {
        let (_dir, path) = on_disk(&intact);
        if shared {
            crate::shared_archive::share_staged(&path);
        }
        let mut archive = crate::shared_archive::open(&path).unwrap();
        assert_eq!(
            shared_sheet_part(&path, &mut archive, "A")
                .unwrap()
                .as_deref(),
            Some("xl/worksheets/sheet1.xml")
        );
        assert_eq!(all_sheet_parts(&path), ["xl/worksheets/sheet1.xml"]);
    }
}

#[test]
fn a_damaged_package_relationships_part_stops_the_shared_sheet_lookup() {
    let root =
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#;
    let mut parts = vec![("_rels/.rels", root)];
    let rels_xml = rels("");
    parts.extend([
        ("xl/workbook.xml", WORKBOOK),
        ("xl/_rels/workbook.xml.rels", rels_xml.as_str()),
    ]);
    for shared in [false, true] {
        let (_dir, path) = on_disk(&wrong_crc(package(&parts), "_rels/.rels"));
        if shared {
            crate::shared_archive::share_staged(&path);
        }
        let mut archive = crate::shared_archive::open(&path).unwrap();
        let error = shared_sheet_part(&path, &mut archive, "A").unwrap_err();
        assert_eq!(error.kind(), "invalid-data", "shared={shared}");
    }
}

#[test]
fn a_styles_relationship_is_followed_to_its_part_or_to_the_default_part() {
    let styles = related("styles", "styles.xml");
    let mut with_part = open(package(&[
        ("xl/workbook.xml", WORKBOOK),
        ("xl/_rels/workbook.xml.rels", &styles),
        ("xl/styles.xml", "<styleSheet/>"),
    ]));
    assert_eq!(
        related_parts(&mut with_part).unwrap().styles,
        "xl/styles.xml"
    );
    let elsewhere = related("styles", "other.xml");
    let mut default_kept = open(package(&[
        ("xl/workbook.xml", WORKBOOK),
        ("xl/_rels/workbook.xml.rels", &elsewhere),
        ("xl/styles.xml", "<styleSheet/>"),
    ]));
    assert_eq!(
        related_parts(&mut default_kept).unwrap().styles,
        "xl/styles.xml"
    );
    let mut renamed = open(package(&[
        ("xl/workbook.xml", WORKBOOK),
        ("xl/_rels/workbook.xml.rels", &elsewhere),
        ("xl/other.xml", "<styleSheet/>"),
    ]));
    assert_eq!(related_parts(&mut renamed).unwrap().styles, "xl/other.xml");
}

#[test]
fn a_styles_or_shared_strings_relationship_with_no_part_anywhere_is_damage() {
    for (kind, target) in [
        ("styles", "styles.xml"),
        ("sharedStrings", "sharedStrings.xml"),
    ] {
        let mut archive = open(package(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", &related(kind, target)),
        ]));
        assert!(is_damaged(related_parts(&mut archive)), "{kind}");
    }
}

#[test]
fn a_package_that_names_no_styles_or_shared_strings_part_gets_the_default_names() {
    let mut archive = open(package(&[
        ("xl/workbook.xml", WORKBOOK),
        ("xl/_rels/workbook.xml.rels", &rels("")),
    ]));
    let parts = related_parts(&mut archive).unwrap();
    assert_eq!(parts.styles, "xl/styles.xml");
    assert_eq!(parts.strings, "xl/sharedStrings.xml");
}

#[test]
fn a_percent_encoded_part_name_that_exists_is_not_damage() {
    let mut archive = open(package(&[
        ("xl/workbook.xml", WORKBOOK),
        (
            "xl/_rels/workbook.xml.rels",
            &related("styles", "my%20styles.xml"),
        ),
        ("xl/my styles.xml", "<styleSheet/>"),
    ]));
    assert!(related_parts(&mut archive).is_ok());
}

#[test]
fn a_relationship_that_leaves_the_package_is_refused_not_damaged() {
    let mut archive = open(package(&[
        ("xl/workbook.xml", WORKBOOK),
        (
            "xl/_rels/workbook.xml.rels",
            &related("styles", "../../styles.xml"),
        ),
    ]));
    assert!(matches!(
        related_parts(&mut archive),
        Err(PartFault::Rejected(_))
    ));
}

#[test]
fn a_sheet_target_outside_the_package_is_refused_and_an_external_one_has_no_part() {
    for (target, refused) in [
        ("../../sheet.xml", true),
        ("https://example.com/s.xml", false),
    ] {
        let rels_xml = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{KIND}/worksheet" Target="{target}"/></Relationships>"#
        );
        let result = sheet_part(&mut open(standard(&rels_xml)), "A");
        match refused {
            true => assert!(matches!(result, Err(PartFault::Rejected(_))), "{target}"),
            false => assert_eq!(result.unwrap(), None, "{target}"),
        }
    }
}

#[test]
fn the_workbook_relationships_part_is_checked_for_its_checksum_when_naming_related_parts() {
    let intact = standard(&rels(""));
    assert!(related_parts(&mut open(intact.clone())).is_ok());
    let mut archive = open(wrong_crc(intact, "xl/_rels/workbook.xml.rels"));
    assert!(is_damaged(related_parts(&mut archive)));
}

#[test]
fn a_workbook_part_named_in_the_package_relationships_is_followed_when_it_exists() {
    let root = |target: &str| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{KIND}/officeDocument" Target="{target}"/></Relationships>"#
        )
    };
    let mut present = open(package(&[
        ("_rels/.rels", &root("xl/book.xml")),
        ("xl/book.xml", WORKBOOK),
    ]));
    assert_eq!(checked_workbook_part(&mut present).unwrap(), "xl/book.xml");
    let mut missing = open(package(&[
        ("_rels/.rels", &root("xl/book.xml")),
        ("xl/workbook.xml", WORKBOOK),
    ]));
    assert_eq!(
        checked_workbook_part(&mut missing).unwrap(),
        "xl/workbook.xml"
    );
}

#[test]
fn a_workbook_part_that_leaves_the_package_is_refused_not_defaulted() {
    let root = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{KIND}/officeDocument" Target="../../book.xml"/></Relationships>"#
    );
    let mut archive = open(package(&[
        ("_rels/.rels", &root),
        ("xl/workbook.xml", WORKBOOK),
    ]));
    assert!(matches!(
        checked_workbook_part(&mut archive),
        Err(PartFault::Rejected(_))
    ));
}

#[test]
fn a_rejected_or_over_limit_fault_is_tagged_as_ours_and_library_text_stays_foreign() {
    let path = Path::new("book.xlsx");
    let tag = |error: &IqlebError| {
        error
            .fields()
            .into_iter()
            .find(|(key, _)| *key == "detailTag")
            .map(|(_, value)| value)
    };
    let rejected =
        PartFault::Rejected("relationship rId1 target leaves the package".into()).into_error(path);
    assert_eq!(tag(&rejected).as_deref(), Some("read-refused"));
    let over = PartFault::Over("xl/workbook.xml exceeds the metadata limit of 5 bytes".into())
        .into_read_error(path);
    assert_eq!(tag(&over).as_deref(), Some("workbook-over-limit"));
    let library = PartFault::Refused("xl/x.xml: zip library text".into()).into_read_error(path);
    assert_eq!(tag(&library).as_deref(), Some("foreign"));
}
