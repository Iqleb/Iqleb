use crate::common::core_fixture;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) const DECKS: [&str; 5] = [
    "powerpoint-shaped.pptx",
    "keynote-shaped.pptx",
    "google-slides-shaped.pptx",
    "arabic-hebrew-slideshow.ppsx",
    "libreoffice-export.pptx",
];

pub(super) fn golden(deck: &str) -> PathBuf {
    let stem = deck.rsplit_once('.').map_or(deck, |(stem, _)| stem);
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("presentation_inspect")
        .join("goldens")
        .join(format!("{stem}.inspect.json"))
}

pub(super) fn deck_file(directory: &Path, deck: &str) -> PathBuf {
    let source = core_fixture("pptx").join(deck);
    let path = directory.join(deck);
    fs::copy(&source, &path).expect("copy corpus deck");
    path
}
