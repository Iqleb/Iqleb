use crate::document_security::WorkControl;

use super::super::{Document, DocumentBlock};
use super::book::{MAX_HELD_TEXT_BYTES, MAX_MODEL_NODES};
use super::content::{CELLS_BUILT, LINK_BYTES_COPIED, LINK_BYTES_EXAMINED};
use super::path::REFERENCE_BYTES_RESOLVED;
use super::{opf, read_epub, EpubReadError};

mod reader_seed;

use reader_seed::{base, book, SeededBook, SHAPES};

const SEED: u32 = 7669;
const SLACK: usize = 256;

struct Reading {
    held_by_package: usize,
    resolved: usize,
    copied: usize,
    examined: usize,
    cells: usize,
    refused: bool,
}

fn held_by_package(seeded: &SeededBook) -> usize {
    let opf = opf::parse(
        &seeded.package,
        seeded.package_document.as_bytes(),
        &WorkControl::default(),
    )
    .expect("parse");
    opf.items
        .values()
        .map(|item| item.href.as_ref().map_or(0, String::len))
        .sum()
}

fn kept_text(document: &Document) -> u64 {
    document.sections[0]
        .blocks
        .iter()
        .map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph
                .runs
                .iter()
                .map(|run| run.text.len() + run.link.as_ref().map_or(0, |link| link.target.len()))
                .sum(),
            DocumentBlock::Image(image) => image.alt_text.as_ref().map_or(0, String::len),
            _ => 0,
        } as u64)
        .sum()
}

fn reading(seeded: &SeededBook) -> Reading {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("book.epub");
    seeded.write(&path);
    let held_by_package = held_by_package(seeded);
    REFERENCE_BYTES_RESOLVED.set(0);
    LINK_BYTES_COPIED.set(0);
    LINK_BYTES_EXAMINED.set(0);
    CELLS_BUILT.set(0);
    let refused = match read_epub(&path) {
        Ok(report) => {
            assert!(kept_text(&report.document) <= MAX_HELD_TEXT_BYTES);
            false
        }
        Err(EpubReadError::Refused { code, .. }) => {
            assert_eq!(code, "limit-exceeded");
            true
        }
        Err(other) => panic!("unexpected error {other}"),
    };
    Reading {
        held_by_package,
        resolved: REFERENCE_BYTES_RESOLVED.get(),
        copied: LINK_BYTES_COPIED.get(),
        examined: LINK_BYTES_EXAMINED.get(),
        cells: CELLS_BUILT.get(),
        refused,
    }
}

fn check(shape: usize) {
    let small_book = book(SEED, shape, base(shape));
    let large_book = book(SEED, shape, 8 * base(shape));
    let small = reading(&small_book);
    let large = reading(&large_book);

    for (counter, small, large) in [
        ("held", small.held_by_package, large.held_by_package),
        ("resolved", small.resolved, large.resolved),
        ("copied", small.copied, large.copied),
        ("examined", small.examined, large.examined),
        ("cells", small.cells, large.cells),
    ] {
        assert!(
            large <= 16 * small + SLACK,
            "shape {shape} {counter}: {small} {large}"
        );
    }
    assert!(large.cells as u64 * 2 <= MAX_MODEL_NODES, "shape {shape}");
    assert!(!small.refused, "shape {shape}");
    assert_eq!(large.refused, shape >= 3, "shape {shape}");
}

#[test]
fn seeded_books_are_held_and_built_in_step_with_the_file() {
    for shape in 0..SHAPES {
        check(shape);
    }
}
