use super::zip_declared_size_boundary::{assert_judged_at_the_bound, filled};
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, IqlebError, OutputFormat};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

pub(super) const MIB: u64 = 1024 * 1024;

pub(super) struct Fields {
    pub(super) central_sizes: usize,
    pub(super) local_sizes: usize,
    pub(super) compressed: u64,
    pub(super) spots: Vec<(String, usize)>,
}

pub(super) fn write_workbook(dir: &Path, to: OutputFormat, name: &str) -> Vec<u8> {
    let rows: String = (0..30)
        .map(|k| format!("{k},s{k},{}\n", k as f64 / 3.0))
        .collect();
    let csv = dir.join("src.csv");
    std::fs::write(&csv, format!("i,s,f\n{rows}")).unwrap();
    let path = dir.join(name);
    convert(&csv, &path, &options_for(to), |_| {}).unwrap();
    std::fs::read(path).unwrap()
}

fn u16_at(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize
}

pub(super) fn fields_of(bytes: &[u8], part: &str) -> Fields {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let entry = archive.by_name(part).unwrap();
    let central = entry.central_header_start() as usize;
    let local = entry.header_start() as usize;
    let compressed = entry.compressed_size();
    let data_start = entry.data_start().unwrap() as usize;
    let mut spots = Vec::new();
    for offset in 20..28 {
        spots.push(("central sizes".to_string(), central + offset));
    }
    for offset in 18..26 {
        spots.push(("local sizes".to_string(), local + offset));
    }
    let central_extra = central + 46 + u16_at(bytes, central + 28);
    for offset in 0..u16_at(bytes, central + 30) {
        spots.push(("central extra".to_string(), central_extra + offset));
    }
    let local_extra = local + 30 + u16_at(bytes, local + 26);
    for offset in 0..u16_at(bytes, local + 28) {
        spots.push(("local extra".to_string(), local_extra + offset));
    }
    if u16_at(bytes, local + 6) & 8 != 0 {
        let descriptor = data_start + compressed as usize;
        for offset in 0..12 {
            spots.push(("data descriptor".to_string(), descriptor + offset));
        }
    }
    Fields {
        central_sizes: central + 20,
        local_sizes: local + 18,
        compressed,
        spots,
    }
}

pub(super) fn declare_uncompressed(bytes: &mut [u8], fields: &Fields, declared: u32) {
    bytes[fields.central_sizes + 4..fields.central_sizes + 8]
        .copy_from_slice(&declared.to_le_bytes());
    bytes[fields.local_sizes + 4..fields.local_sizes + 8].copy_from_slice(&declared.to_le_bytes());
}

pub(super) fn refusals(dir: &Path, name: &str, bytes: &[u8]) -> [Option<IqlebError>; 2] {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    let output = dir.join("out.csv");
    let _ = std::fs::remove_file(&output);
    [
        convert(&path, &output, &options_for(OutputFormat::Csv), |_| {}).err(),
        inspect(&path, None).err(),
    ]
}

pub(super) fn assert_damaged(error: &IqlebError, label: &str) {
    assert_eq!(error.kind(), "invalid-data", "{label}: {error}");
    assert!(!error.to_string().contains("memory"), "{label}: {error}");
    assert!(
        !format!("{:?}", error.fields()).contains("\"foreign\""),
        "{label}: {error}"
    );
}

fn assert_not_a_memory_refusal(error: &IqlebError, label: &str) {
    assert_ne!(error.kind(), "needs-memory", "{label}: {error}");
    assert!(
        ["invalid-data", "decompression-bomb"].contains(&error.kind()),
        "{label}: {error}"
    );
}

#[test]
fn ods_size_fields_flipped_wherever_they_land_never_give_the_memory_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = write_workbook(dir.path(), OutputFormat::Ods, "ok.ods");
    let fields = fields_of(&bytes, "content.xml");
    assert!(fields.spots.len() >= 16);
    for (label, at) in &fields.spots {
        let mut mutant = bytes.clone();
        mutant[*at] ^= 0xFF;
        for error in refusals(dir.path(), "m.ods", &mutant).into_iter().flatten() {
            assert_not_a_memory_refusal(&error, &format!("{label} {at}"));
        }
    }
}

#[test]
fn xlsx_size_fields_flipped_wherever_they_land_never_give_the_memory_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = write_workbook(dir.path(), OutputFormat::Xlsx, "ok.xlsx");
    for part in [
        "xl/styles.xml",
        "xl/worksheets/sheet1.xml",
        "xl/workbook.xml",
    ] {
        let fields = fields_of(&bytes, part);
        for (label, at) in &fields.spots {
            let mut mutant = bytes.clone();
            mutant[*at] ^= 0xFF;
            for error in refusals(dir.path(), "m.xlsx", &mutant)
                .into_iter()
                .flatten()
            {
                assert_not_a_memory_refusal(&error, &format!("{part} {label} {at}"));
            }
        }
    }
}

#[test]
fn xlsx_styles_declaring_more_than_deflate_can_expand_is_refused_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = write_workbook(dir.path(), OutputFormat::Xlsx, "ok.xlsx");
    let fields = fields_of(&bytes, "xl/styles.xml");
    declare_uncompressed(&mut bytes, &fields, (32 * MIB) as u32);
    for error in refusals(dir.path(), "m.xlsx", &bytes) {
        assert_damaged(&error.expect("a lie must be refused"), "styles");
    }
}

fn copied_package(
    bytes: &[u8],
    method: CompressionMethod,
    change: impl Fn(String, Vec<u8>) -> (String, Vec<u8>),
) -> zip::ZipWriter<Cursor<Vec<u8>>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(method);
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().to_string();
        let mut body = Vec::new();
        entry.read_to_end(&mut body).unwrap();
        let (name, body) = change(name, body);
        zip.start_file(name, options).unwrap();
        zip.write_all(&body).unwrap();
    }
    zip
}

fn replaced(body: Vec<u8>, from: &str, to: &str) -> Vec<u8> {
    String::from_utf8(body).unwrap().replace(from, to).into()
}

pub(super) fn xlsx_with_shared_strings(dir: &Path) -> Vec<u8> {
    let bytes = write_workbook(dir, OutputFormat::Xlsx, "ok.xlsx");
    let mut zip = copied_package(&bytes, CompressionMethod::Deflated, |name, body| {
        let body = if name == "xl/_rels/workbook.xml.rels" {
            replaced(
                body,
                "</Relationships>",
                "<Relationship Id=\"rIdSst\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>",
            )
        } else {
            body
        };
        (name, body)
    });
    zip.start_file("xl/sharedStrings.xml", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"1\" uniqueCount=\"1\"><si><t>x</t></si></sst>")
        .unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn xlsx_shared_strings_declaring_more_than_deflate_can_expand_is_refused_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = xlsx_with_shared_strings(dir.path());
    assert!(refusals(dir.path(), "m.xlsx", &bytes)
        .into_iter()
        .all(|error| error.is_none()));
    let fields = fields_of(&bytes, "xl/sharedStrings.xml");
    declare_uncompressed(&mut bytes, &fields, (200 * MIB) as u32);
    for error in refusals(dir.path(), "m.xlsx", &bytes) {
        assert_damaged(&error.expect("a lie must be refused"), "shared strings");
    }
}

pub(super) fn rewrite_entry(
    bytes: &[u8],
    part: &str,
    change: impl Fn(Vec<u8>) -> Vec<u8>,
) -> Vec<u8> {
    copied_package(bytes, CompressionMethod::Deflated, |name, body| {
        let body = if name == part { change(body) } else { body };
        (name, body)
    })
    .finish()
    .unwrap()
    .into_inner()
}

pub(super) fn csv_of(dir: &Path, name: &str, bytes: &[u8]) -> Result<String, IqlebError> {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    let output = dir.join("out.csv");
    convert(&path, &output, &options_for(OutputFormat::Csv), |_| {})?;
    Ok(std::fs::read_to_string(output).unwrap())
}

#[test]
fn trailing_bytes_and_a_cut_character_keep_their_old_results() {
    let dir = tempfile::tempdir().unwrap();
    for (to, name, cut_kind) in [
        (OutputFormat::Ods, "ok.ods", "invalid-data"),
        (OutputFormat::Xlsx, "ok.xlsx", "invalid-data"),
    ] {
        let bytes = write_workbook(dir.path(), to, name);
        let clean = csv_of(dir.path(), name, &bytes).unwrap();
        let mut trailing = bytes.clone();
        trailing.extend_from_slice(b"trailing bytes");
        let result = csv_of(dir.path(), name, &trailing);
        assert_eq!(result.as_ref().ok(), Some(&clean), "{name}: {result:?}");
        let part = if name.ends_with("ods") {
            "content.xml"
        } else {
            "xl/worksheets/sheet1.xml"
        };
        let cut = rewrite_entry(&bytes, part, |mut body| {
            let at = body.windows(2).position(|pair| pair == b"s1").unwrap();
            body.splice(at..at + 2, [0xC3]);
            body
        });
        let error = csv_of(dir.path(), name, &cut).unwrap_err();
        assert_eq!(error.kind(), cut_kind, "{name}: {error}");
    }
}

const BUDGET_CHILD: &str = "IQLEB_ZIP_DECLARED_SIZE_CHILD";

fn in_child_with_budget(budget_mb: u64) -> bool {
    if std::env::var(BUDGET_CHILD).is_ok() {
        return true;
    }
    let name = std::thread::current().name().unwrap().to_string();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--nocapture"])
        .env(BUDGET_CHILD, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child with a {budget_mb} MiB budget failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

const SENTENCE: &str = "needs more memory to convert than is safe to use";

#[test]
fn an_ods_sheet_named_with_another_iqleb_sentence_follows_the_byte_level_fact() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let named = rewrite_entry(
        &write_workbook(dir.path(), OutputFormat::Ods, "a.ods"),
        "content.xml",
        |body| {
            let text = String::from_utf8(body).unwrap();
            let marker = "<table:table table:name=\"";
            let start = text.find(marker).unwrap() + marker.len();
            let end = start + text[start..].find('"').unwrap();
            format!("{}{SENTENCE}{}", &text[..start], &text[end..]).into_bytes()
        },
    );
    let honest = filled(&named, "content.xml", 107_000);
    assert_judged_at_the_bound(dir.path(), &honest, "content.xml", 64 * MIB, "needs-memory");
}

fn with_renamed_part(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    let (relative_from, relative_to) =
        (from.trim_start_matches("xl/"), to.trim_start_matches("xl/"));
    copied_package(
        bytes,
        CompressionMethod::Deflated,
        |name, body| match name.as_str() {
            "xl/_rels/workbook.xml.rels" => (name, replaced(body, relative_from, relative_to)),
            "[Content_Types].xml" => (name, replaced(body, from, to)),
            part if part == from => (to.to_string(), body),
            _ => (name, body),
        },
    )
    .finish()
    .unwrap()
    .into_inner()
}

#[test]
fn an_xlsx_part_named_with_another_iqleb_sentence_follows_the_byte_level_fact() {
    let dir = tempfile::tempdir().unwrap();
    let part = format!("xl/worksheets/{SENTENCE}.xml");
    let named = with_renamed_part(
        &write_workbook(dir.path(), OutputFormat::Xlsx, "a.xlsx"),
        "xl/worksheets/sheet1.xml",
        &part,
    );
    assert!(csv_of(dir.path(), "named.xlsx", &named).is_ok());
    let honest = filled(&named, "xl/styles.xml", 26_500);
    assert_judged_at_the_bound(
        dir.path(),
        &honest,
        "xl/styles.xml",
        16 * MIB,
        "read-failed",
    );
}

fn stored_ods(dir: &Path, padding: usize) -> Vec<u8> {
    let bytes = write_workbook(dir, OutputFormat::Ods, "a.ods");
    copied_package(&bytes, CompressionMethod::Stored, |name, mut body| {
        if name == "content.xml" {
            let end = body.iter().rposition(|byte| *byte == b'<').unwrap();
            body.splice(end..end, std::iter::repeat_n(b' ', padding));
        }
        (name, body)
    })
    .finish()
    .unwrap()
    .into_inner()
}

#[test]
fn a_stored_ods_is_damaged_only_when_its_declared_size_differs_from_the_stored_bytes() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let small = stored_ods(dir.path(), 0);
    assert!(csv_of(dir.path(), "small.ods", &small).is_ok());
    let fields = fields_of(&small, "content.xml");
    let mut lie = small.clone();
    declare_uncompressed(&mut lie, &fields, (100 * MIB) as u32);
    for error in refusals(dir.path(), "lie.ods", &lie) {
        assert_damaged(&error.expect("a lie must be refused"), "stored lie");
    }

    let large = stored_ods(dir.path(), 65 * MIB as usize);
    for error in refusals(dir.path(), "large.ods", &large) {
        let error = error.expect("content beyond the ceiling must be refused");
        assert_eq!(error.kind(), "needs-memory", "{error}");
    }
}
