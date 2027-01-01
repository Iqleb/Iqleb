use crate::common::cut_file::assert_cut_is_seen;
use crate::common::error_fields::field_text as field;
use crate::common::parallel;
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const KEPT_KIND: &str = "decompression-bomb";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

pub(super) fn xlsx_bytes(method: CompressionMethod) -> Vec<u8> {
    xlsx_without(method, "")
}

fn xlsx_without(method: CompressionMethod, skipped: &str) -> Vec<u8> {
    let strings: String = (0..30)
        .map(|row| format!("<si><t>name {row}</t></si>"))
        .collect();
    let rows: String = (0..30)
        .map(|row| {
            format!(
                r#"<row r="{n}"><c r="A{n}"><v>{id}</v></c><c r="B{n}" t="s"><v>{row}</v></c><c r="C{n}"><v>{value}</v></c></row>"#,
                n = row + 1,
                id = row + 1000,
                value = f64::from(row) / 3.0 + 0.5
            )
        })
        .collect();
    let parts = [
        ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string()),
        ("xl/workbook.xml", format!(r#"<workbook xmlns="{MAIN}" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet" sheetId="1" r:id="rId1"/></sheets></workbook>"#)),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#.to_string()),
        ("xl/worksheets/sheet1.xml", format!(r#"<worksheet xmlns="{MAIN}"><sheetData>{rows}</sheetData></worksheet>"#)),
        ("xl/sharedStrings.xml", format!(r#"<sst xmlns="{MAIN}" count="30" uniqueCount="30">{strings}</sst>"#)),
    ];
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(method);
    for (name, body) in parts.into_iter().filter(|(name, _)| *name != skipped) {
        writer.start_file(name, options).expect("start entry");
        writer.write_all(body.as_bytes()).expect("write entry");
    }
    writer.finish().expect("finish package").into_inner()
}

type Offence = fn(&IqlebError) -> Option<String>;

fn offence(error: &IqlebError) -> Option<String> {
    if error.kind() == KEPT_KIND {
        return None;
    }
    let text = error.to_string();
    let tag = field(error, "detailTag");
    (error.kind() != "invalid-data" || tag == "foreign")
        .then(|| format!("{} {tag}: {text}", error.kind()))
}

fn check(
    bytes: &[u8],
    label: &str,
    input: &Path,
    offence: Offence,
    offenders: &mut Vec<String>,
) -> bool {
    fs::write(input, bytes).expect("write damaged package");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let refusals = [
        convert(input, &input.with_extension("csv"), &options, |_| {}).err(),
        inspect(input, None).err(),
    ];
    for error in refusals.iter().flatten() {
        if let Some(text) = offence(error) {
            offenders.push(format!("{label}: {text}"));
        }
    }
    refusals[0].is_some()
}

pub(super) fn sweep(test: &str, extension: &str, original: &[u8], offence: Offence) {
    let swept = parallel::in_processes(test, 1..original.len(), |indexes| {
        sweep_indexes(extension, original, offence, indexes)
    });
    assert!(swept.is_none_or(|swept| swept == original.len() - 1));
}

fn sweep_indexes(
    extension: &str,
    original: &[u8],
    offence: Offence,
    indexes: impl Iterator<Item = usize>,
) -> usize {
    let directory = tempfile::tempdir().expect("scratch directory");
    let input = directory.path().join(format!("damaged.{extension}"));
    let mut offenders = Vec::new();
    assert!(!check(original, "intact", &input, offence, &mut offenders));
    assert!(offenders.is_empty(), "intact: {offenders:?}");
    let mut swept = 0;
    for index in indexes {
        swept += 1;
        let mut flipped = original.to_vec();
        flipped[index] ^= 0xff;
        check(
            &flipped,
            &format!("flip {index}"),
            &input,
            offence,
            &mut offenders,
        );
        let seen = check(
            &original[..index],
            &format!("cut {index}"),
            &input,
            offence,
            &mut offenders,
        );
        assert_cut_is_seen(extension, original, index, seen);
    }
    assert!(
        offenders.is_empty(),
        "{} offenders\n{}",
        offenders.len(),
        offenders.join("\n")
    );
    swept
}

#[test]
fn every_flip_and_truncation_of_a_deflated_xlsx_is_invalid_data_without_foreign() {
    sweep(
        "xlsx_damage_tags::every_flip_and_truncation_of_a_deflated_xlsx_is_invalid_data_without_foreign",
        "xlsx",
        &xlsx_bytes(CompressionMethod::Deflated),
        offence,
    );
}

#[test]
fn every_flip_and_truncation_of_a_stored_xlsx_is_invalid_data_without_foreign() {
    sweep(
        "xlsx_damage_tags::every_flip_and_truncation_of_a_stored_xlsx_is_invalid_data_without_foreign",
        "xlsx",
        &xlsx_bytes(CompressionMethod::Stored),
        offence,
    );
}

fn refusal_of(skipped: &str) -> (String, String, String) {
    let directory = tempfile::tempdir().expect("scratch directory");
    let input = directory.path().join("missing.xlsx");
    fs::write(&input, xlsx_without(CompressionMethod::Deflated, skipped)).expect("write package");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = convert(&input, &directory.path().join("out.csv"), &options, |_| {})
        .expect_err("a package without its part is refused");
    (
        error.kind().to_owned(),
        field(&error, "detailTag"),
        error.to_string(),
    )
}

#[test]
fn a_package_without_its_workbook_part_is_invalid_data_tagged_workbook_damaged() {
    let (kind, tag, text) = refusal_of("xl/workbook.xml");
    assert_eq!(
        (kind.as_str(), tag.as_str()),
        ("invalid-data", "workbook-damaged"),
        "{text}"
    );
    assert!(text.contains("xl/workbook.xml"), "{text}");
}

#[test]
fn a_sheet_without_its_relationship_is_invalid_data_tagged_workbook_damaged() {
    let (kind, tag, text) = refusal_of("xl/_rels/workbook.xml.rels");
    assert_eq!(
        (kind.as_str(), tag.as_str()),
        ("invalid-data", "workbook-damaged"),
        "{text}"
    );
    assert!(text.contains("has no part to read"), "{text}");
}
