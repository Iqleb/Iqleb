use std::path::{Path, PathBuf};

use iqleb_core::{ConvertOptions, ConvertReport, NoteKind, OutputFormat, SheetSelector};

pub(crate) fn deck(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("deck-render")
        .join("decks")
        .join(format!("{name}.pptx"))
}

pub(crate) fn huge_deck() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("deck-image")
        .join("huge-slide.pptx")
}

pub(crate) fn options(to: OutputFormat, slide: Option<usize>) -> ConvertOptions {
    ConvertOptions {
        to,
        sheet: slide.map(SheetSelector::Index),
        ..ConvertOptions::default()
    }
}

pub(crate) fn convert(
    input: &Path,
    dir: &Path,
    options: &ConvertOptions,
) -> (PathBuf, Result<ConvertReport, iqleb_core::IqlebError>) {
    let output = dir.join(format!("slide.{}", options.to.extension()));
    let result = iqleb_core::convert(input, &output, options, |_| {});
    (output, result)
}

pub(crate) fn convert_png(
    name: &str,
    dir: &Path,
    slide: Option<usize>,
) -> (PathBuf, Result<ConvertReport, iqleb_core::IqlebError>) {
    convert(&deck(name), dir, &options(OutputFormat::Png, slide))
}

pub(crate) fn kinds(report: &ConvertReport) -> Vec<NoteKind> {
    report
        .note_details
        .iter()
        .map(|detail| detail.kind)
        .collect()
}

pub(crate) fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
