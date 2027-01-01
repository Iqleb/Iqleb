use crate::archive_routes::tar_with;
use crate::common::{iqleb, run_on, stderr_of};
use image::{DynamicImage, ImageFormat};

fn blank(format: ImageFormat) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    DynamicImage::new_luma8(2, 2)
        .write_to(&mut bytes, format)
        .unwrap();
    bytes.into_inner()
}

fn bmp_that_claims(side: u32) -> Vec<u8> {
    let mut bytes = blank(ImageFormat::Bmp);
    bytes[18..22].copy_from_slice(&side.to_le_bytes());
    bytes[22..26].copy_from_slice(&side.to_le_bytes());
    bytes
}

fn tiff_that_claims(side: u32) -> Vec<u8> {
    let mut bytes = blank(ImageFormat::Tiff);
    for tag in [256_u16, 257] {
        let at = bytes
            .windows(8)
            .position(|entry| entry[..2] == tag.to_le_bytes() && entry[4..] == [1, 0, 0, 0])
            .unwrap();
        bytes[at + 8..at + 12].copy_from_slice(&side.to_le_bytes());
    }
    bytes
}

fn refusal_for(entry: &str, page: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let tar = tar_with(
        dir.path(),
        "book.tar",
        &[("1.png", &blank(ImageFormat::Png)), (entry, page)],
    );
    let zip = dir.path().join("book.zip");
    let packed = run_on(&["convert", "-o", zip.to_str().unwrap()], &tar);
    assert!(packed.status.success(), "{}", stderr_of(&packed));
    let book = dir.path().join("book.cbz");
    std::fs::rename(&zip, &book).unwrap();
    let refused = iqleb()
        .args(["convert", "--to", "pdf"])
        .arg(&book)
        .env("IQLEB_MEMORY_BUDGET_MB", "256")
        .output()
        .unwrap();
    assert!(!refused.status.success());
    stderr_of(&refused)
}

#[test]
fn a_page_above_the_memory_budget_is_named_by_book_page_and_entry() {
    for (entry, page, reason) in [
        (
            "art/2.tif",
            tiff_that_claims(8_800),
            "this page image needs about 309760000 bytes",
        ),
        (
            "art/2.bmp",
            bmp_that_claims(16_000),
            "the decoder refused it",
        ),
    ] {
        let message = refusal_for(entry, &page);
        assert!(!message.contains("page-0000"), "{message}");
        assert!(message.contains(reason), "{message}");
        assert!(
            message.contains(&format!("book.cbz (page 2, {entry})' needs more memory")),
            "{message}"
        );
    }
}
