use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::*;

fn arithmetic_jpeg() -> Vec<u8> {
    let mut page = jpeg(8, 8);
    let frame = page
        .windows(2)
        .position(|marker| marker == [0xFF, 0xC0])
        .unwrap();
    page[frame + 1] = 0xC9;
    page
}

fn encoded_as(format: image::ImageFormat) -> Vec<u8> {
    encoded(&gradient(8, 8), format)
}

fn bmp_with(at: usize, value: u32) -> Vec<u8> {
    let mut page = encoded_as(image::ImageFormat::Bmp);
    page[at..at + 4].copy_from_slice(&value.to_le_bytes());
    page
}

fn tiff_with_old_jpeg_compression() -> Vec<u8> {
    let mut page = encoded_as(image::ImageFormat::Tiff);
    let field = page
        .windows(8)
        .position(|entry| entry == [3, 1, 3, 0, 1, 0, 0, 0])
        .unwrap();
    page[field + 8] = 6;
    page
}

#[test]
fn a_page_in_an_unsupported_variant_is_named_by_book_page_and_entry() {
    for (entry, body, variant) in [
        ("art/2.jpg", arithmetic_jpeg(), "JPEG variant"),
        ("art/2.bmp", bmp_with(30, 4), "BMP variant"),
        (
            "art/2.tif",
            tiff_with_old_jpeg_compression(),
            "TIFF variant",
        ),
    ] {
        let (error, message) = refusal(&[(entry, &body), ("1.png", &png(2, 2))]);
        assert_eq!(error.kind(), "read-failed", "{message}");
        assert!(message.contains(variant), "{message}");
        let named = format!("Failed while reading 'book.cbz (page 2, {entry})': ");
        assert!(message.starts_with(&named), "{message}");
    }
}

#[test]
fn a_page_past_the_side_limit_is_named_by_book_page_and_entry() {
    let mut page = bmp_with(18, 60_000);
    page[22..26].copy_from_slice(&60_000_u32.to_le_bytes());
    let (error, message) = refusal(&[("1.png", &png(2, 2)), ("big.bmp", &page)]);
    assert_eq!(error.kind(), "needs-memory", "{message}");
    assert!(
        message.starts_with("'book.cbz (page 2, big.bmp)' is 60,000 px wide"),
        "{message}"
    );
}

#[test]
fn a_conversion_cancelled_between_pages_does_not_show_the_private_folder() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    let page = png(4, 4);
    cbz(&input, &[("1.png", &page), ("2.png", &page)]);
    let cancellation = ConversionCancellation::new();
    let error = iqleb_core::convert_on_existing(
        &input,
        &work(dir.path(), "book.pdf"),
        &pdf_options(),
        OnExisting::Replace,
        &cancellation,
        |progress| {
            if progress.bytes_read != Some(0) {
                cancellation.cancel();
            }
        },
    )
    .unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    let message = shown(&error, &input);
    assert!(message.contains("'book.cbz (page 2, 2.png)'"), "{message}");
}
