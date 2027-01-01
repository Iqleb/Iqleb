use crate::common::csv_text::csv_text;
use crate::common::error_fields::tag_text as tag;
use crate::common::packages::{central_header, wrong_crc};
use std::path::Path;

use iqleb_core::IqlebError;

use crate::xlsb_short_records::{
    full, record, row, wide, workbook_part, workbook_parts, write_parts,
};

const CELL_ST: u16 = 0x06;
const CONSUMED_MEMBERS: [&str; 2] = ["xl/workbook.bin", "xl/styles.bin"];
const NAMED_MEMBERS: [&str; 4] = [
    "xl/workbook.bin",
    "xl/styles.bin",
    "xl/sharedStrings.bin",
    "xl/worksheets/sheet1.bin",
];
const UNCONSUMED_MEMBERS: [&str; 3] = [
    "[Content_Types].xml",
    "_rels/.rels",
    "xl/_rels/workbook.bin.rels",
];

fn id_parts() -> Vec<(&'static str, Vec<u8>)> {
    workbook_parts(&[row(0), record(CELL_ST, &full(0, 0, &wide("id")))])
}

fn workbook(dir: &Path) -> Vec<u8> {
    std::fs::read(write_parts(dir, "valid.xlsb", id_parts())).unwrap()
}

fn convert_bytes(dir: &Path, bytes: &[u8]) -> Result<String, IqlebError> {
    let input = dir.join("input.xlsb");
    std::fs::write(&input, bytes).unwrap();
    csv_text(&input)
}

#[test]
fn a_wrong_checksum_on_a_member_the_reader_consumes_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    for member in CONSUMED_MEMBERS {
        let error = convert_bytes(dir.path(), &wrong_crc(&valid, member))
            .expect_err("a wrong stored checksum must be refused");
        assert_eq!(error.kind(), "invalid-data", "{member}: {error}");
        assert_eq!(tag(&error), "excel-undecodable", "{member}: {error}");
        assert!(
            error
                .to_string()
                .contains("expected an Excel (.xlsb) workbook:"),
            "{member}: {error}"
        );
    }
}

#[test]
fn a_wrong_checksum_on_any_other_member_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    for member in [
        "xl/_rels/workbook.bin.rels",
        "xl/sharedStrings.bin",
        "xl/worksheets/sheet1.bin",
    ] {
        let result = convert_bytes(dir.path(), &wrong_crc(&valid, member));
        assert!(result.is_err(), "{member}");
    }
}

#[test]
fn a_workbook_with_correct_checksums_converts_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    assert_eq!(convert_bytes(dir.path(), &valid).unwrap(), "id\n");
    let mut trailing = valid.clone();
    trailing.extend([0u8; 7]);
    assert_eq!(convert_bytes(dir.path(), &trailing).unwrap(), "id\n");
}

fn three_sheet_parts() -> Vec<(&'static str, Vec<u8>)> {
    let sheet = |text: &str| {
        let mut dimension = Vec::new();
        for value in [0u32, 10, 0, 9] {
            dimension.extend(value.to_le_bytes());
        }
        let mut part = record(0x81, &[]);
        part.extend(record(0x94, &dimension));
        part.extend(record(0x91, &[]));
        part.extend(row(0));
        part.extend(record(CELL_ST, &full(0, 0, &wide(text))));
        part.extend(record(0x92, &[]));
        part
    };
    let mut workbook = record(0x99, &[0, 0, 0, 0]);
    let mut relationships = String::from(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for number in 1..=3u32 {
        let mut bundle = 0u32.to_le_bytes().to_vec();
        bundle.extend(number.to_le_bytes());
        bundle.extend(wide(&format!("rId{number}")));
        bundle.extend(wide(&format!("Sheet{number}")));
        workbook.extend(record(0x9C, &bundle));
        relationships.push_str(&format!(
            r#"<Relationship Id="rId{number}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{number}.bin"/>"#
        ));
    }
    relationships.push_str("</Relationships>");
    workbook.extend(record(0x90, &[]));
    workbook.extend(record(0x9D, &[0; 4]));
    let mut parts = workbook_parts(&[]);
    parts.retain(|(entry, _)| !entry.starts_with("xl/worksheets/") && *entry != "xl/workbook.bin");
    parts.retain(|(entry, _)| *entry != "xl/_rels/workbook.bin.rels");
    parts.push(("xl/_rels/workbook.bin.rels", relationships.into_bytes()));
    parts.push(("xl/workbook.bin", workbook));
    parts.push(("xl/worksheets/sheet1.bin", sheet("first")));
    parts.push(("xl/worksheets/sheet2.bin", sheet("second")));
    parts.push(("xl/worksheets/sheet3.bin", sheet("third")));
    parts
}

fn three_sheets(dir: &Path) -> Vec<u8> {
    std::fs::read(write_parts(dir, "three.xlsb", three_sheet_parts())).unwrap()
}

fn central_name_replaced(bytes: &[u8], member: &str, replacement: &str) -> Vec<u8> {
    assert_eq!(member.len(), replacement.len());
    let mut damaged = bytes.to_vec();
    let at = central_header(bytes, member) + 46;
    damaged[at..at + member.len()].copy_from_slice(replacement.as_bytes());
    damaged
}

#[test]
fn a_central_name_changed_to_a_sibling_sheets_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = three_sheets(dir.path());
    assert!(convert_bytes(dir.path(), &valid).is_ok());
    for (member, sibling, first_sheet_still_reads) in [
        ("xl/worksheets/sheet2.bin", "xl/worksheets/sheet3.bin", true),
        (
            "xl/worksheets/sheet1.bin",
            "xl/worksheets/sheet2.bin",
            false,
        ),
        ("xl/worksheets/sheet3.bin", "xl/worksheets/sheet1.bin", true),
    ] {
        let error = convert_bytes(dir.path(), &central_name_replaced(&valid, member, sibling))
            .expect_err("a part named as another part must be refused");
        if first_sheet_still_reads {
            assert_eq!(error.kind(), "invalid-data", "{member}: {error}");
            assert!(
                error
                    .to_string()
                    .contains("expected an Excel (.xlsb) workbook:"),
                "{member}: {error}"
            );
        }
    }
}

fn local_header_of(bytes: &[u8], member: &str) -> usize {
    let central = central_header(bytes, member);
    u32::from_le_bytes(bytes[central + 42..central + 46].try_into().unwrap()) as usize
}

fn assert_refused_as_damaged(dir: &Path, bytes: &[u8], what: &str) {
    let error = convert_bytes(dir, bytes).expect_err(what);
    assert_eq!(error.kind(), "invalid-data", "{what}: {error}");
    assert!(
        error
            .to_string()
            .contains("expected an Excel (.xlsb) workbook:"),
        "{what}: {error}"
    );
}

#[test]
fn a_damaged_name_on_a_member_the_reader_consumes_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    for member in CONSUMED_MEMBERS {
        let central = central_header(&valid, member);
        let local = local_header_of(&valid, member);
        let mut name = valid.clone();
        name[central + 46 + member.len() - 1] = b'x';
        assert!(
            convert_bytes(dir.path(), &name).is_err(),
            "{member} central name"
        );
        let mut local_name = valid.clone();
        local_name[local + 30 + member.len() - 1] = b'x';
        assert_refused_as_damaged(dir.path(), &local_name, &format!("{member} local name"));
    }
}

#[test]
fn a_local_name_changed_to_a_sibling_sheets_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = three_sheets(dir.path());
    let member = "xl/worksheets/sheet2.bin";
    let mut damaged = valid.clone();
    let at = local_header_of(&valid, member) + 30;
    damaged[at..at + member.len()].copy_from_slice(b"xl/worksheets/sheet3.bin");
    assert_refused_as_damaged(dir.path(), &damaged, "local sibling name");
}

#[test]
fn a_local_header_cut_by_the_end_of_the_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    let central = central_header(&valid, "xl/worksheets/sheet1.bin");
    for from_end in [1, 10, 29] {
        let mut damaged = valid.clone();
        let offset = (valid.len() - from_end) as u32;
        damaged[central + 42..central + 46].copy_from_slice(&offset.to_le_bytes());
        assert!(
            convert_bytes(dir.path(), &damaged).is_err(),
            "{from_end} bytes from the end"
        );
    }
}

#[test]
fn a_cut_styles_part_keeps_its_own_sentence_when_the_checksum_is_wrong_too() {
    let dir = tempfile::tempdir().unwrap();
    let mut parts = workbook_parts(&[]);
    for (entry, body) in parts.iter_mut() {
        if *entry == "xl/styles.bin" {
            body.truncate(body.len() - 3);
        }
    }
    let cut = std::fs::read(write_parts(dir.path(), "cut.xlsb", parts)).unwrap();
    let alone = convert_bytes(dir.path(), &cut).unwrap_err().to_string();
    let with_wrong_crc = convert_bytes(dir.path(), &wrong_crc(&cut, "xl/styles.bin"))
        .unwrap_err()
        .to_string();
    assert_eq!(alone, with_wrong_crc);
}

#[test]
fn a_size_field_off_by_one_with_intact_data_converts_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    for member in CONSUMED_MEMBERS {
        let central = central_header(&valid, member);
        let local = local_header_of(&valid, member);
        let mut larger = valid.clone();
        for at in [central + 24, local + 22] {
            let size = u32::from_le_bytes(larger[at..at + 4].try_into().unwrap()) + 1;
            larger[at..at + 4].copy_from_slice(&size.to_le_bytes());
        }
        assert_eq!(
            convert_bytes(dir.path(), &larger).unwrap(),
            "id\n",
            "{member}"
        );
    }
}

#[test]
fn a_damaged_local_signature_or_name_length_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    let local = local_header_of(&valid, "xl/worksheets/sheet1.bin");
    for at in [0, 1, 2, 3] {
        let mut signature = valid.clone();
        signature[local + at] ^= 0x20;
        assert!(
            convert_bytes(dir.path(), &signature).is_err(),
            "local signature byte {at}"
        );
    }
    let mut length = valid.clone();
    length[local + 26] += 1;
    assert_refused_as_damaged(dir.path(), &length, "local name length");
}

#[test]
fn a_wrong_checksum_on_a_consumed_member_of_a_real_workbook_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chart-sheets/charted.xlsb"),
    )
    .unwrap();
    assert!(convert_bytes(dir.path(), &valid).is_ok());
    for member in CONSUMED_MEMBERS {
        assert_refused_as_damaged(dir.path(), &wrong_crc(&valid, member), member);
    }
}

#[test]
fn a_local_name_length_that_leaves_the_data_where_it_was_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    let local = local_header_of(&valid, "xl/worksheets/sheet1.bin");
    assert_eq!(valid[local + 28], 0);
    let mut damaged = valid.clone();
    damaged[local + 26] -= 1;
    damaged[local + 28] += 1;
    assert_refused_as_damaged(dir.path(), &damaged, "local name and extra lengths");
}

#[test]
fn a_sheet_named_with_the_damaged_wording_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let name = "the Excel reader could not decode this file; it is probably damaged";
    let mut parts = id_parts();
    parts[1].1 = workbook_part(name);
    let bytes = std::fs::read(write_parts(dir.path(), "named.xlsb", parts)).unwrap();
    assert_eq!(convert_bytes(dir.path(), &bytes).unwrap(), "id\n");
    assert_refused_as_damaged(dir.path(), &wrong_crc(&bytes, "xl/workbook.bin"), "named");
}

fn reordered_workbook(dir: &Path, first: &str) -> Vec<u8> {
    let mut parts = id_parts();
    let at = parts.iter().position(|(entry, _)| *entry == first).unwrap();
    let part = parts.remove(at);
    parts.insert(0, part);
    std::fs::read(write_parts(dir, "reordered.xlsb", parts)).unwrap()
}

#[test]
fn a_consumed_member_stored_first_is_checked_like_any_other() {
    let dir = tempfile::tempdir().unwrap();
    for member in CONSUMED_MEMBERS {
        let valid = reordered_workbook(dir.path(), member);
        let first_entry = valid.windows(4).position(|window| window == b"PK\x01\x02");
        assert_eq!(first_entry, Some(central_header(&valid, member)));
        assert_eq!(
            convert_bytes(dir.path(), &valid).unwrap(),
            "id\n",
            "{member}"
        );
        assert_refused_as_damaged(dir.path(), &wrong_crc(&valid, member), member);
    }
}

#[test]
fn a_local_name_mismatch_on_every_consumed_member_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    for member in NAMED_MEMBERS {
        let mut damaged = valid.clone();
        let at = local_header_of(&valid, member) + 30 + member.len() - 1;
        damaged[at] = b'x';
        assert_refused_as_damaged(dir.path(), &damaged, member);
    }
}

#[test]
fn an_unconsumed_member_converts_with_a_wrong_checksum_or_local_name_except_the_workbook_rels() {
    let dir = tempfile::tempdir().unwrap();
    let valid = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chart-sheets/charted.xlsb"),
    )
    .unwrap();
    let expected = convert_bytes(dir.path(), &valid).unwrap();
    for member in UNCONSUMED_MEMBERS {
        let mut renamed = valid.clone();
        let at = local_header_of(&valid, member) + 30 + member.len() - 1;
        renamed[at] = b'x';
        if member == "xl/_rels/workbook.bin.rels" {
            assert_refused_as_damaged(dir.path(), &renamed, member);
        } else {
            assert_eq!(
                convert_bytes(dir.path(), &renamed).unwrap(),
                expected,
                "{member} local name"
            );
        }
    }
    for member in &UNCONSUMED_MEMBERS[..2] {
        assert_eq!(
            convert_bytes(dir.path(), &wrong_crc(&valid, member)).unwrap(),
            expected,
            "{member} checksum"
        );
    }
}

#[test]
fn central_entries_with_comments_and_extra_fields_are_walked_to_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("padded.xlsb");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (entry, body) in three_sheet_parts() {
        let mut options = zip::write::FileOptions::<zip::write::ExtendedFileOptions>::default()
            .with_file_comment("c".repeat(300));
        options
            .add_extra_field(0x1234, vec![b'e'; 300].as_slice(), true)
            .unwrap();
        zip.start_file(entry, options).unwrap();
        std::io::Write::write_all(&mut zip, &body).unwrap();
    }
    zip.finish().unwrap();
    let valid = std::fs::read(path).unwrap();
    assert!(convert_bytes(dir.path(), &valid).is_ok());
    let damaged = central_name_replaced(
        &valid,
        "xl/worksheets/sheet2.bin",
        "xl/worksheets/sheet3.bin",
    );
    assert_refused_as_damaged(dir.path(), &damaged, "sibling name behind padded entries");
}

#[test]
fn an_unreadable_header_of_an_unconsumed_entry_does_not_hide_a_consumed_name_mismatch() {
    let dir = tempfile::tempdir().unwrap();
    let cells = [row(0), record(CELL_ST, &full(0, 0, &wide("id")))];
    let mut parts = workbook_parts(&cells);
    parts.insert(0, ("docProps/app.xml", b"<Properties/>".to_vec()));
    let valid = std::fs::read(write_parts(dir.path(), "props.xlsb", parts)).unwrap();
    assert_eq!(convert_bytes(dir.path(), &valid).unwrap(), "id\n");
    let unconsumed = central_header(&valid, "docProps/app.xml");
    for offset in [
        valid.len() - 1,
        valid.len() - 10,
        valid.len() - 29,
        u32::MAX as usize,
    ] {
        let mut cut = valid.clone();
        cut[unconsumed + 42..unconsumed + 46].copy_from_slice(&(offset as u32).to_le_bytes());
        assert!(convert_bytes(dir.path(), &cut).is_err(), "offset {offset}");
    }
    let mut damaged = valid.clone();
    let near_end = (valid.len() - 10) as u32;
    damaged[unconsumed + 42..unconsumed + 46].copy_from_slice(&near_end.to_le_bytes());
    let member = "xl/worksheets/sheet1.bin";
    let at = local_header_of(&valid, member) + 30 + member.len() - 1;
    damaged[at] = b'x';
    assert_refused_as_damaged(
        dir.path(),
        &damaged,
        "cut unconsumed header, bad consumed name",
    );
}

fn archive_of(parts: Vec<(&str, Vec<u8>)>, comment: Vec<u8>) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (entry, body) in parts {
        zip.start_file(entry, options).unwrap();
        std::io::Write::write_all(&mut zip, &body).unwrap();
    }
    zip.set_raw_comment(comment.into_boxed_slice()).unwrap();
    zip.finish().unwrap().into_inner()
}

fn with_member(
    first: Option<(&'static str, &[u8])>,
    extra: &[(&'static str, &[u8])],
) -> Vec<(&'static str, Vec<u8>)> {
    let cells = [row(0), record(CELL_ST, &full(0, 0, &wide("id")))];
    let mut parts = workbook_parts(&cells);
    for (entry, body) in extra {
        parts.push((*entry, body.to_vec()));
    }
    if let Some((entry, body)) = first {
        parts.insert(0, (entry, body.to_vec()));
    }
    parts
}

#[test]
fn bytes_after_the_central_directory_are_never_read_as_entries() {
    let dir = tempfile::tempdir().unwrap();
    let plain = archive_of(with_member(None, &[]), vec![b'c'; 100]);
    assert_eq!(convert_bytes(dir.path(), &plain).unwrap(), "id\n");
    let mut decoy = vec![0u8; 6];
    decoy.extend(15u16.to_le_bytes());
    decoy.extend([0u8; 16]);
    decoy.extend(b"xl/workbook.bin");
    let crafted = archive_of(with_member(None, &[]), decoy);
    assert_eq!(convert_bytes(dir.path(), &crafted).unwrap(), "id\n");
}

#[test]
fn a_name_that_is_not_utf8_or_not_a_consumed_part_is_never_checked() {
    let dir = tempfile::tempdir().unwrap();
    let names = [
        "docProps/app.xml",
        "xl/calcChain.bin",
        "xl/worksheets/_rels/sheet1.bin.rels",
    ];
    let extra: Vec<(&'static str, &[u8])> =
        names.iter().map(|name| (*name, &b"<P/>"[..])).collect();
    let valid = archive_of(with_member(None, &extra), Vec::new());
    assert_eq!(convert_bytes(dir.path(), &valid).unwrap(), "id\n");
    for name in names {
        let mut renamed = valid.clone();
        let at = local_header_of(&valid, name) + 30 + name.len() - 1;
        renamed[at] = b'x';
        assert_eq!(
            convert_bytes(dir.path(), &renamed).unwrap(),
            "id\n",
            "{name}"
        );
    }
    let mut not_utf8 = valid.clone();
    let name = "docProps/app.xml";
    not_utf8[central_header(&valid, name) + 46 + name.len() - 1] = 0xFF;
    not_utf8[local_header_of(&valid, name) + 30 + name.len() - 1] = 0xFE;
    assert_eq!(convert_bytes(dir.path(), &not_utf8).unwrap(), "id\n");
}

#[test]
fn entries_with_long_names_are_walked_past() {
    let dir = tempfile::tempdir().unwrap();
    let long: &'static str =
        Box::leak(format!("docProps/{}.xml", "a".repeat(300)).into_boxed_str());
    let mut parts = three_sheet_parts();
    parts.insert(0, (long, b"<P/>".to_vec()));
    let valid = archive_of(parts, Vec::new());
    assert!(convert_bytes(dir.path(), &valid).is_ok());
    let damaged = central_name_replaced(
        &valid,
        "xl/worksheets/sheet2.bin",
        "xl/worksheets/sheet3.bin",
    );
    assert_refused_as_damaged(dir.path(), &damaged, "sibling name behind a long name");
}

#[test]
fn two_consumed_names_that_differ_only_in_ascii_case_are_a_duplicate() {
    let dir = tempfile::tempdir().unwrap();
    let mut parts = three_sheet_parts();
    let body = parts
        .iter()
        .find(|(entry, _)| *entry == "xl/worksheets/sheet1.bin")
        .unwrap()
        .1
        .clone();
    parts.push(("xl/worksheets/sheet1.BIN", body));
    let bytes = archive_of(parts, Vec::new());
    assert_refused_as_damaged(dir.path(), &bytes, "sheet1.bin and sheet1.BIN");
}

#[test]
fn two_unconsumed_entries_with_the_same_name_are_refused_as_a_duplicate() {
    let dir = tempfile::tempdir().unwrap();
    let extra: [(&'static str, &[u8]); 2] =
        [("docProps/app.xml", b"<P/>"), ("docProps/app.xmm", b"<P/>")];
    let valid = archive_of(with_member(None, &extra), Vec::new());
    let mut doubled = valid.clone();
    let name = "docProps/app.xmm";
    doubled[central_header(&valid, name) + 46 + name.len() - 1] = b'l';
    doubled[local_header_of(&valid, name) + 30 + name.len() - 1] = b'l';
    assert_refused_as_damaged(dir.path(), &doubled, name);
}

#[test]
fn a_central_name_one_byte_shorter_than_a_consumed_local_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let valid = workbook(dir.path());
    let central = central_header(&valid, "xl/styles.bin");
    let mut damaged = valid.clone();
    damaged[central + 28] -= 1;
    damaged[central + 30] += 1;
    assert_refused_as_damaged(dir.path(), &damaged, "styles name cut by one byte");
}
