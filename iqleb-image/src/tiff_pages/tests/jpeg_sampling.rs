use super::support::*;

const FINER_CHROMA: &[u8] = include_bytes!("../../../tests/support/finer_chroma.jpg");
const VERTICAL_THREE: &[u8] = include_bytes!("../../../tests/support/vertical_three.jpg");
const FINER: &str =
    "chroma sampled finer than luma across the image in its JPEG data is unsupported";

fn page(tiled: bool, chunks: Vec<&[u8]>) -> Vec<u8> {
    JpegPage {
        size: (16, 8 * chunks.len() as u32),
        chunk: (16, 8),
        tiled,
        photometric: 6,
        samples: 3,
        extra: None,
        chunks,
    }
    .bytes()
}

fn with_sampling(frame: u8, luma: u8) -> Vec<u8> {
    let mut jpeg = VERTICAL_THREE.to_vec();
    let at = jpeg
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC0])
        .unwrap();
    jpeg[at + 1] = frame;
    jpeg[at + 11] = luma;
    jpeg
}

#[test]
fn finer_chroma_in_any_strip_or_tile_is_refused_by_name() {
    for tiled in [false, true] {
        for chunks in [vec![FINER_CHROMA], vec![VERTICAL_THREE, FINER_CHROMA]] {
            assert_refused_everywhere(&page(tiled, chunks), FINER);
        }
    }
}

#[test]
fn a_horizontal_factor_of_three_is_refused_by_name() {
    for frame in [0xC0, 0xC1, 0xC2] {
        assert_refused_everywhere(
            &page(false, vec![&with_sampling(frame, 0x31)]),
            "sampling factor 3 in its JPEG data is unsupported",
        );
    }
}

#[test]
fn a_vertical_factor_of_three_keeps_decoding() {
    let expected = crate::decode_from_memory(VERTICAL_THREE)
        .unwrap()
        .to_rgba8();
    for tiled in [false, true] {
        let bytes = page(tiled, vec![VERTICAL_THREE]);
        let (_dir, path) = write_fixture(&bytes, "vertical.tiff");
        for decoded in [
            crate::decode_from_path(&path),
            crate::decode_from_memory(&bytes),
        ] {
            let (width, height, pixels) = decoded.unwrap().to_rgba8();
            assert_eq!((width, height), (expected.0, expected.1));
            assert!(pixels
                .iter()
                .zip(&expected.2)
                .all(|(got, want)| got.abs_diff(*want) <= 3));
        }
    }
}

#[test]
fn frame_families_keep_their_sentence() {
    for (frame, family) in [(0xC5, "differential"), (0xC9, "arithmetic-coded")] {
        assert_refused_everywhere(
            &page(false, vec![&with_sampling(frame, 0x13)]),
            &format!("{family} JPEG compression is unsupported"),
        );
    }
}
