use super::zip_declared_size::{
    assert_damaged, declare_uncompressed, fields_of, refusals, rewrite_entry, write_workbook,
    xlsx_with_shared_strings, Fields, MIB,
};
use iqleb_core::OutputFormat;
use std::io::Write;
use std::path::Path;

const DEFLATE_BOUND: u64 = 1032;

fn filler(length: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            b'a' + (state % 26) as u8
        })
        .collect()
}

pub(super) fn filled(bytes: &[u8], part: &str, length: usize) -> Vec<u8> {
    rewrite_entry(bytes, part, |mut body| {
        let end = body.iter().rposition(|byte| *byte == b'<').unwrap();
        body.splice(end..end, filler(length));
        body
    })
}

pub(super) fn kinds(dir: &Path, name: &str, bytes: &[u8]) -> Vec<String> {
    refusals(dir, name, bytes)
        .into_iter()
        .map(|error| error.map_or_else(|| "ok".into(), |error| error.kind().to_string()))
        .collect()
}

fn bound_of(fields: &Fields, limit: u64) -> u64 {
    let bound = fields.compressed * DEFLATE_BOUND;
    assert!(bound > limit && bound < limit + 4 * MIB, "{bound}");
    bound
}

fn file_name(part: &str) -> &'static str {
    if part.contains('/') {
        "m.xlsx"
    } else {
        "m.ods"
    }
}

fn assert_kinds(dir: &Path, bytes: &[u8], expected: &str, label: &str) {
    let name = file_name(label.split(' ').next().unwrap());
    assert_eq!(kinds(dir, name, bytes), [expected, expected], "{label}");
}

pub(super) fn assert_judged_at_the_bound(
    dir: &Path,
    honest: &[u8],
    part: &str,
    limit: u64,
    at_bound: &str,
) {
    assert_eq!(kinds(dir, file_name(part), honest), ["ok", "ok"]);
    let fields = fields_of(honest, part);
    let bound = bound_of(&fields, limit);
    for (declared, expected) in [
        (bound - 1, at_bound),
        (bound, at_bound),
        (bound + 1, "invalid-data"),
        (bound + MIB, "invalid-data"),
    ] {
        let mut lie = honest.to_vec();
        declare_uncompressed(&mut lie, &fields, declared as u32);
        assert_kinds(dir, &lie, expected, &format!("{part} {declared}"));
        for error in refusals(dir, file_name(part), &lie).into_iter().flatten() {
            if expected == "invalid-data" {
                assert_damaged(&error, &format!("{part} {declared}"));
            }
        }
        let mut trailing = lie.clone();
        trailing.extend_from_slice(b"trailing bytes after the end of central directory");
        assert_kinds(
            dir,
            &trailing,
            expected,
            &format!("{part} {declared} trailing"),
        );
    }
}

#[test]
fn xlsx_styles_are_damaged_one_byte_above_what_deflate_can_expand_to() {
    let dir = tempfile::tempdir().unwrap();
    let xlsx = write_workbook(dir.path(), OutputFormat::Xlsx, "a.xlsx");
    let honest = filled(&xlsx, "xl/styles.xml", 26_500);
    assert_judged_at_the_bound(
        dir.path(),
        &honest,
        "xl/styles.xml",
        16 * MIB,
        "read-failed",
    );
}

#[test]
fn xlsx_shared_strings_are_damaged_one_byte_above_what_deflate_can_expand_to() {
    let dir = tempfile::tempdir().unwrap();
    let honest = filled(
        &xlsx_with_shared_strings(dir.path()),
        "xl/sharedStrings.xml",
        108_000,
    );
    assert_judged_at_the_bound(
        dir.path(),
        &honest,
        "xl/sharedStrings.xml",
        64 * MIB,
        "read-failed",
    );
}

#[test]
fn a_size_lie_in_a_part_the_rule_does_not_judge_is_not_called_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let ods = write_workbook(dir.path(), OutputFormat::Ods, "a.ods");
    let xlsx = write_workbook(dir.path(), OutputFormat::Xlsx, "a.xlsx");
    for (bytes, part) in [
        (&ods, "styles.xml"),
        (&ods, "meta.xml"),
        (&xlsx, "xl/workbook.xml"),
        (&xlsx, "xl/worksheets/sheet1.xml"),
    ] {
        let mut lie = bytes.clone();
        let fields = fields_of(&lie, part);
        declare_uncompressed(&mut lie, &fields, (80 * MIB) as u32);
        assert_kinds(dir.path(), &lie, "ok", &format!("{part} lie"));
    }
}

#[test]
fn a_styles_lie_not_above_the_limit_is_not_called_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let honest = write_workbook(dir.path(), OutputFormat::Xlsx, "a.xlsx");
    let fields = fields_of(&honest, "xl/styles.xml");
    assert!(fields.compressed * DEFLATE_BOUND < MIB);
    for (declared, expected) in [
        (MIB, "ok"),
        (16 * MIB - 1, "ok"),
        (16 * MIB, "ok"),
        (16 * MIB + 1, "invalid-data"),
    ] {
        let mut lie = honest.clone();
        declare_uncompressed(&mut lie, &fields, declared as u32);
        assert_kinds(
            dir.path(),
            &lie,
            expected,
            &format!("xl/styles.xml {declared}"),
        );
    }
}

#[test]
fn a_method_the_zip_reader_cannot_open_is_never_judged_by_the_rule() {
    let dir = tempfile::tempdir().unwrap();
    let ods = write_workbook(dir.path(), OutputFormat::Ods, "a.ods");
    let honest = filled(&ods, "content.xml", 107_000);
    let fields = fields_of(&honest, "content.xml");
    let bound = bound_of(&fields, 64 * MIB);
    for method in [9u16, 12, 93, 99] {
        for declared in [bound + 1, bound + MIB] {
            let mut lie = honest.clone();
            declare_uncompressed(&mut lie, &fields, declared as u32);
            for at in [fields.central_sizes - 10, fields.local_sizes - 10] {
                lie[at..at + 2].copy_from_slice(&method.to_le_bytes());
            }
            assert_eq!(
                kinds(dir.path(), "m.ods", &lie),
                ["read-failed", "read-failed"],
                "{method} {declared}"
            );
        }
    }
}

#[test]
fn an_xlsx_sheet_named_with_another_iqleb_sentence_follows_the_byte_level_fact() {
    let dir = tempfile::tempdir().unwrap();
    let named = rewrite_entry(
        &write_workbook(dir.path(), OutputFormat::Xlsx, "a.xlsx"),
        "xl/workbook.xml",
        |body| {
            let text = String::from_utf8(body).unwrap();
            let start = text.find("<sheet name=\"").unwrap() + "<sheet name=\"".len();
            let end = start + text[start..].find('"').unwrap();
            let name = "needs more memory to convert than is safe to use";
            format!("{}{name}{}", &text[..start], &text[end..]).into_bytes()
        },
    );
    let honest = filled(&named, "xl/styles.xml", 26_500);
    assert_judged_at_the_bound(
        dir.path(),
        &honest,
        "xl/styles.xml",
        16 * MIB,
        "read-failed",
    );
}

#[test]
fn a_shared_strings_lie_not_above_the_limit_is_not_called_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let honest = xlsx_with_shared_strings(dir.path());
    let fields = fields_of(&honest, "xl/sharedStrings.xml");
    assert!(fields.compressed * DEFLATE_BOUND < MIB);
    for (declared, expected) in [
        (MIB, "ok"),
        (40 * MIB, "ok"),
        (64 * MIB - 1, "ok"),
        (64 * MIB, "ok"),
        (64 * MIB + 1, "invalid-data"),
    ] {
        let mut lie = honest.clone();
        declare_uncompressed(&mut lie, &fields, declared as u32);
        assert_kinds(
            dir.path(),
            &lie,
            expected,
            &format!("xl/sharedStrings.xml {declared}"),
        );
    }
}

fn ods_with_many_entries(count: usize) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("mimetype", options).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    zip.start_file("content.xml", options).unwrap();
    zip.write_all(b"<office:document-content/>").unwrap();
    for index in 0..count {
        zip.start_file(format!("pad/{index}"), options).unwrap();
    }
    let mut bytes = zip.finish().unwrap().into_inner();
    let mut at = 0;
    while let Some(found) = bytes[at..]
        .windows(4)
        .position(|w| w == [0x50, 0x4b, 0x01, 0x02])
    {
        let header = at + found;
        bytes[header + 24..header + 28].copy_from_slice(&(u32::MAX - 1).to_le_bytes());
        at = header + 46;
    }
    bytes
}

#[test]
fn a_package_declaring_more_than_any_memory_budget_is_refused_as_a_bomb() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = ods_with_many_entries(4096);
    assert_eq!(
        kinds(dir.path(), "m.ods", &bytes),
        ["decompression-bomb", "decompression-bomb"]
    );
}
