use crate::common::cut_file::assert_cut_is_seen;
use crate::common::error_fields::tag_text as tag;
use crate::common::parallel;
use crate::common::xls_book::write_xls;
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::collections::BTreeMap;
use std::path::Path;

const LIBRARY_TEXT: [&str; 5] = [
    "Xls error",
    "Xlsb error",
    "Xlsx error",
    "End of stream",
    "Cfb error",
];

fn is_memory_refusal(error: &IqlebError) -> bool {
    error.to_string().contains("memory")
}

fn wrong(error: &IqlebError) -> Option<String> {
    let text = error.to_string();
    if is_memory_refusal(error) {
        return None;
    }
    let banned = LIBRARY_TEXT.iter().any(|marker| text.contains(marker));
    let foreign = error.kind() == "read-failed" && tag(error).contains("foreign");
    (banned || foreign).then(|| format!("{} {} {text}", error.kind(), tag(error)))
}

fn sweep(dir: &Path, name: &str, mutants: impl Iterator<Item = (String, Vec<u8>)>) -> usize {
    let mut refused = 0;
    let mut wrongly: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (label, bytes) in mutants {
        let path = dir.join(name);
        std::fs::write(&path, &bytes).unwrap();
        let output = dir.join("m.csv");
        let _ = std::fs::remove_file(&output);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let converted = convert(&path, &output, &options, |_| {});
        let inspected = inspect(&path, None);
        if let Err(error) = &converted {
            refused += 1;
            if let Some(text) = wrong(error) {
                wrongly
                    .entry(text)
                    .or_default()
                    .push(format!("convert {label}"));
            }
        }
        if let Err(error) = &inspected {
            if let Some(text) = wrong(error) {
                wrongly
                    .entry(text)
                    .or_default()
                    .push(format!("inspect {label}"));
            }
        }
    }
    let summary: Vec<String> = wrongly
        .iter()
        .map(|(text, labels)| format!("{text} <- {} e.g. {}", labels.len(), labels[0]))
        .collect();
    assert!(summary.is_empty(), "{}", summary.join("\n"));
    refused
}

fn sampled(length: usize, stride: usize) -> Vec<usize> {
    (0..length)
        .filter(move |position| {
            *position < 1024
                || position % stride == 0
                || (position % 512 <= 2)
                || (position + 2) % 512 <= 2
        })
        .collect()
}

fn flips(test: &str, name: &str, bytes: &[u8]) -> Option<usize> {
    let positions = sampled(bytes.len(), 61);
    parallel::in_processes(test, 0..positions.len(), |picked| {
        let dir = tempfile::tempdir().unwrap();
        sweep(
            dir.path(),
            name,
            picked.map(|at| {
                let position = positions[at];
                let mut mutant = bytes.to_vec();
                mutant[position] ^= 0xFF;
                (format!("flip {position}"), mutant)
            }),
        )
    })
}

fn cuts(test: &str, name: &str, bytes: &[u8]) -> Option<usize> {
    let positions = sampled(bytes.len(), 37);
    parallel::in_processes(test, 0..positions.len(), |picked| {
        let dir = tempfile::tempdir().unwrap();
        let extension = name.rsplit_once('.').unwrap().1;
        picked
            .map(|at| {
                let length = positions[at];
                let cut = (format!("cut {length}"), bytes[..length].to_vec());
                let refused = sweep(dir.path(), name, std::iter::once(cut));
                assert_cut_is_seen(extension, bytes, length, refused == 1);
                refused
            })
            .sum()
    })
}

fn small_xls(dir: &Path) -> Vec<u8> {
    std::fs::read(write_xls(dir, "ok.xls", "hello", 300, 1)).unwrap()
}

fn errors_xlsb() -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/error-cells/errors.xlsb"),
    )
    .unwrap()
}

#[test]
fn every_flipped_byte_of_an_xls_is_refused_in_our_words_or_converts() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = small_xls(dir.path());
    let test = "xls_xlsb_damaged_wording::every_flipped_byte_of_an_xls_is_refused_in_our_words_or_converts";
    assert!(flips(test, "m.xls", &bytes).is_none_or(|refused| refused > 20));
}

#[test]
fn every_truncated_xls_is_refused_in_our_words() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = small_xls(dir.path());
    let test = "xls_xlsb_damaged_wording::every_truncated_xls_is_refused_in_our_words";
    assert!(cuts(test, "m.xls", &bytes).is_none_or(|refused| refused > 20));
}

#[test]
fn every_flipped_byte_of_an_xlsb_is_refused_in_our_words_or_converts() {
    let test = "xls_xlsb_damaged_wording::every_flipped_byte_of_an_xlsb_is_refused_in_our_words_or_converts";
    assert!(flips(test, "m.xlsb", &errors_xlsb()).is_none_or(|refused| refused > 20));
}

#[test]
fn every_truncated_xlsb_is_refused_in_our_words() {
    let test = "xls_xlsb_damaged_wording::every_truncated_xlsb_is_refused_in_our_words";
    assert!(cuts(test, "m.xlsb", &errors_xlsb()).is_none_or(|refused| refused > 20));
}
