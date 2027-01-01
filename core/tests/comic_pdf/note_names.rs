use image::{ExtendedColorType, ImageEncoder};
use iqleb_core::NoteKind;

use super::support::*;
use crate::images::icc_fixtures;

fn animated_gif(frames: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
    for _ in 0..frames {
        encoder
            .encode_frame(image::Frame::new(gradient(8, 8).to_rgba8()))
            .unwrap();
    }
    drop(encoder);
    out
}

fn png_with_a_gray_profile() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder
        .set_icc_profile(icc_fixtures::gray_profile())
        .unwrap();
    encoder
        .write_image(&[1, 2, 3, 4, 5, 6], 2, 1, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn notes(entries: &[(&str, &[u8])]) -> Vec<(NoteKind, String)> {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(&input, entries);
    let report = convert(&input, &work(dir.path(), "book.pdf")).unwrap();
    let book = input.display().to_string();
    report
        .note_details
        .iter()
        .map(|detail| detail.kind)
        .zip(
            report
                .notes
                .iter()
                .map(|note| note.replace(&book, "book.cbz")),
        )
        .collect()
}

#[test]
fn an_animated_page_is_named_by_book_page_and_entry_without_advice_a_book_refuses() {
    assert_eq!(
        notes(&[("1.png", &png(4, 4)), ("art/2.gif", &animated_gif(5))]),
        [(
            NoteKind::FrameChosen,
            "'book.cbz (page 2, art/2.gif)' holds 5 frames; put the first in the PDF.".to_string()
        )]
    );
}

#[test]
fn a_dropped_colour_profile_names_the_book_the_page_and_the_entry() {
    assert_eq!(
        notes(&[
            ("1.png", &png(4, 4)),
            ("art/2.png", &png_with_a_gray_profile())
        ]),
        [(
            NoteKind::ColorProfileDropped,
            "'book.cbz (page 2, art/2.png)': colour profile dropped; colours may shift."
                .to_string()
        )]
    );
}
