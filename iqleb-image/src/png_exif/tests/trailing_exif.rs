use super::fixture_helpers::*;
use super::*;

#[test]
fn a_trailing_exif_chunk_orients_like_one_before_the_image_data() {
    for (name, png) in variants() {
        let plain = pixels(&png);
        for orientation in 1..=8u16 {
            let chunk = exif_chunk(orientation);
            let before = with_chunk(&png, &chunk, false);
            let after = with_chunk(&png, &chunk, true);
            assert_eq!(pixels(&after), pixels(&before), "{name} {orientation}");
            assert_eq!(
                read_header_from_memory(&after).unwrap(),
                read_header_from_memory(&before).unwrap(),
                "{name} {orientation}"
            );
            let (width, height, _) = pixels(&after);
            let swapped = orientation >= 5;
            assert_eq!(
                (width, height) == (plain.1, plain.0),
                swapped && plain.0 != plain.1,
                "{name} {orientation}"
            );
            assert_eq!(
                read_header_from_memory(&after).unwrap().reoriented,
                orientation != 1,
                "{name} {orientation}"
            );
            if orientation == 1 {
                assert_eq!(pixels(&after), plain, "{name}");
            } else if name != "apng" {
                assert_ne!(pixels(&after), plain, "{name} {orientation}");
            }
        }
    }
}

#[test]
fn a_malformed_trailing_chunk_leaves_the_decode_untouched() {
    for (name, png) in variants() {
        let expected = (pixels(&png), read_header_from_memory(&png).unwrap());
        for (kind, chunk) in hostile_trailers() {
            let hostile = with_chunk(&png, &chunk, true);
            assert_eq!(
                (pixels(&hostile), read_header_from_memory(&hostile).unwrap()),
                expected,
                "{name} {kind}"
            );
        }
        let mut cut = png.clone();
        cut.truncate(png.len() - 12);
        cut.extend_from_slice(&exif_chunk(6)[..10]);
        assert_eq!(pixels(&cut), expected.0, "{name} cut inside the chunk");
    }
}

#[test]
fn the_first_valid_exif_chunk_wins() {
    let png = interlaced_gray_png(7, 5);
    let mut bad = exif_chunk(3);
    let last = bad.len() - 1;
    bad[last] ^= 0xff;
    let oriented = |chunks: &[&[u8]], png: &[u8]| {
        let mut out = png.to_vec();
        for chunk in chunks {
            out = with_chunk(&out, chunk, true);
        }
        pixels(&out)
    };
    let six = oriented(&[&exif_chunk(6)], &png);
    assert_ne!(six, pixels(&png));
    assert_eq!(oriented(&[&exif_chunk(6), &exif_chunk(3)], &png), six);
    assert_eq!(oriented(&[&bad, &exif_chunk(6)], &png), six);
    let before = with_chunk(&png, &exif_chunk(1), false);
    assert_eq!(oriented(&[&exif_chunk(6)], &before), pixels(&png));
}

#[test]
fn the_walk_gives_up_after_a_bounded_number_of_non_image_chunks() {
    let png = interlaced_gray_png(7, 5);
    let padded = |count: usize| {
        let filler = png_chunk(b"tEXt", &[]).repeat(count);
        with_chunk(&png, &[filler, exif_chunk(6)].concat(), true)
    };
    assert_ne!(pixels(&padded(100)), pixels(&png));
    assert_eq!(pixels(&padded(100_000)), pixels(&png));
}
