use crate::common::parallel;
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;

const LIBRARY_TEXT: [&str; 11] = [
    "deflate",
    "checksum",
    "declared uncompressed size",
    "cannot decode input",
    "Xml error",
    "Xml attribute",
    "Ods error",
    "Parse float",
    "ill-formed",
    "invalid Zip",
    "file not found in archive",
];

const OUR_OWN_SENTENCES: [&str; 9] = [
    "not a workbook",
    "exceeds limit of",
    "this workbook has 0 sheets",
    "has no part to read",
    "in sheet XML",
    "Password required to decrypt",
    "compression method not supported",
    "Xlsx error: File not found 'xl/workbook.xml'",
    "XML element depth is",
];

fn write_workbook(dir: &Path, to: OutputFormat, name: &str) -> Vec<u8> {
    let rows: String = (0..30)
        .map(|k| format!("{k},s{k},{}\n", k as f64 / 3.0))
        .collect();
    let csv = dir.join("src.csv");
    std::fs::write(&csv, format!("i,s,f\n{rows}")).unwrap();
    let path = dir.join(name);
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(&csv, &path, &options, |_| {}).unwrap();
    std::fs::read(path).unwrap()
}

fn assert_in_our_words(error: &IqlebError, mutant: &str) {
    let text = error.to_string();
    let fields = format!("{:?}", error.fields());
    for banned in LIBRARY_TEXT {
        assert!(
            !text.contains(banned) && !fields.contains(banned),
            "{mutant}: {text} {fields}"
        );
    }
    if OUR_OWN_SENTENCES
        .iter()
        .any(|sentence| text.contains(sentence))
    {
        return;
    }
    assert!(
        ["invalid-data", "empty-input", "decompression-bomb"].contains(&error.kind()),
        "{mutant}: {text}"
    );
    assert!(!fields.contains("\"foreign\""), "{mutant}: {text} {fields}");
}

fn sweep(dir: &Path, name: &str, mutants: impl Iterator<Item = (String, Vec<u8>)>) -> usize {
    let mut refused = 0;
    for (label, bytes) in mutants {
        let path = dir.join(name);
        std::fs::write(&path, &bytes).unwrap();
        let output = dir.join("m.csv");
        let _ = std::fs::remove_file(&output);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        if let Err(error) = convert(&path, &output, &options, |_| {}) {
            refused += 1;
            assert_in_our_words(&error, &label);
        }
        if let Err(error) = iqleb_core::inspect(&path, None) {
            assert_in_our_words(&error, &label);
        }
    }
    refused
}

fn flips<'a>(
    bytes: &'a [u8],
    positions: impl Iterator<Item = usize> + 'a,
) -> impl Iterator<Item = (String, Vec<u8>)> + 'a {
    positions.map(|position| {
        let mut mutant = bytes.to_vec();
        mutant[position] ^= 0xFF;
        (format!("flip {position}"), mutant)
    })
}

fn cuts<'a>(
    bytes: &'a [u8],
    positions: impl Iterator<Item = usize> + 'a,
) -> impl Iterator<Item = (String, Vec<u8>)> + 'a {
    positions.map(|cut| (format!("cut {cut}"), bytes[..cut].to_vec()))
}

fn every_cut_is_refused(test: &str, to: OutputFormat, extension: &str) {
    let dir = tempfile::tempdir().unwrap();
    let bytes = write_workbook(dir.path(), to, &format!("ok.{extension}"));
    let refused = parallel::in_processes(test, 0..bytes.len(), |positions| {
        let all = positions.clone().count();
        let refused = sweep(
            dir.path(),
            &format!("m.{extension}"),
            cuts(&bytes, positions),
        );
        assert_eq!(refused, all, "a cut was read as a whole file");
        refused
    });
    assert!(refused.is_none_or(|refused| refused > 50));
}

#[test]
fn every_flipped_byte_of_an_xlsx_is_refused_in_our_words_or_converts() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = write_workbook(dir.path(), OutputFormat::Xlsx, "ok.xlsx");
    let refused = parallel::in_processes(
        "workbook_damaged_wording::every_flipped_byte_of_an_xlsx_is_refused_in_our_words_or_converts",
        0..bytes.len(),
        |positions| sweep(dir.path(), "m.xlsx", flips(&bytes, positions)),
    );
    assert!(refused.is_none_or(|refused| refused > 50));
}

#[test]
fn every_truncated_xlsx_is_refused_in_our_words() {
    every_cut_is_refused(
        "workbook_damaged_wording::every_truncated_xlsx_is_refused_in_our_words",
        OutputFormat::Xlsx,
        "xlsx",
    );
}

#[test]
fn every_flipped_byte_of_an_ods_is_refused_in_our_words_or_converts() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = write_workbook(dir.path(), OutputFormat::Ods, "ok.ods");
    let refused = parallel::in_processes(
        "workbook_damaged_wording::every_flipped_byte_of_an_ods_is_refused_in_our_words_or_converts",
        0..bytes.len(),
        |positions| sweep(dir.path(), "m.ods", flips(&bytes, positions)),
    );
    assert!(refused.is_none_or(|refused| refused > 50));
}

#[test]
fn every_truncated_ods_is_refused_in_our_words() {
    every_cut_is_refused(
        "workbook_damaged_wording::every_truncated_ods_is_refused_in_our_words",
        OutputFormat::Ods,
        "ods",
    );
}
