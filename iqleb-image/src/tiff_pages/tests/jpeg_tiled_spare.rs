use super::support::*;

const FOUR_SAMPLES: &[u8] = include_bytes!("../../../tests/support/raw_samples_four.jpg");

fn page(width: u32, tiled: bool, extra: Option<u16>) -> Vec<u8> {
    let count = if tiled { width.div_ceil(24) } else { 1 };
    JpegPage {
        size: (width, 16),
        chunk: (24, 16),
        tiled,
        photometric: 2,
        samples: 4,
        extra,
        chunks: vec![FOUR_SAMPLES; count as usize],
    }
    .bytes()
}

fn colours(bytes: &[u8]) -> Vec<u8> {
    let (_dir, path) = write_fixture(bytes, "spare.tiff");
    crate::decode_from_path(&path)
        .unwrap()
        .inner()
        .to_rgb8()
        .into_raw()
}

fn repeated(one: &[u8], width: usize) -> Vec<u8> {
    one.chunks(24 * 3)
        .flat_map(|row| row.iter().copied().cycle().take(width * 3))
        .collect()
}

#[test]
fn jpeg_tiles_with_a_spare_sample_that_overhang_the_width_are_refused_by_name() {
    for (width, extra) in [(25, 0), (36, 0), (36, 3)] {
        assert_refused_everywhere(
            &page(width, true, Some(extra)),
            "JPEG-compressed tiles with a spare sample are unsupported when the tiles do not fit the width",
        );
    }
}

#[test]
fn other_jpeg_pages_with_a_fourth_sample_keep_their_colours() {
    let strip = colours(&page(24, false, Some(0)));
    assert!(strip.iter().any(|level| *level != strip[0]));
    for (width, extra) in [
        (8, Some(0)),
        (20, Some(0)),
        (24, Some(0)),
        (48, Some(0)),
        (24, Some(2)),
        (36, Some(2)),
        (36, None),
    ] {
        assert_eq!(
            colours(&page(width, true, extra)),
            repeated(&strip, width as usize),
            "{width} {extra:?}"
        );
    }
}
