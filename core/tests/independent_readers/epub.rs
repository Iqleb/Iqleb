use std::process::Command;

use super::fixtures::{lists, picture, right_to_left, structure, tables};
use super::pictures::png_bytes;
use super::support::*;
use super::tool::outputs_of;

#[test]
#[ignore]
fn epubcheck_accepts_every_epub_without_a_warning() {
    for document in [
        structure(),
        lists(),
        tables(),
        right_to_left(),
        picture(&png_bytes()),
    ] {
        let epub = epub_on_disk(&document);
        let (output, errors) = outputs_of(Command::new("epubcheck").arg(&epub.path));
        for text in [output, errors] {
            assert!(
                !text.contains("WARNING(") && !text.contains("WARNING - "),
                "{text}"
            );
        }
    }
}

#[test]
#[ignore]
fn pandoc_reads_the_text_of_every_epub_in_order() {
    for document in [structure(), lists(), tables(), right_to_left()] {
        let json = pandoc_json(&epub_on_disk(&document));
        let actual: Vec<String> = pandoc_texts(&json)
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect();
        assert_same(&actual, &iqleb_texts(&document));
    }
}

#[test]
#[ignore]
fn pandoc_exposes_the_epub_headings_and_the_link() {
    let json = pandoc_json(&epub_on_disk(&structure())).to_string();
    assert!(json.contains("{\"t\":\"Header\",\"c\":[1,"), "{json}");
    assert!(json.contains("{\"t\":\"Header\",\"c\":[2,"), "{json}");
    assert!(json.contains("\"https://example.org/page\""), "{json}");
}

#[test]
#[ignore]
fn pandoc_finds_the_picture_of_an_epub_unchanged() {
    let png = png_bytes();
    let epub = epub_on_disk(&picture(&png));
    assert_eq!(pandoc_media(&epub), [png]);
}
