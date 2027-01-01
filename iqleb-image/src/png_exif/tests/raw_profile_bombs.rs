use super::fixture_helpers::*;
use super::*;

fn orientation(data: &[u8]) -> Option<Orientation> {
    orientation_of(&png_profile::payload(b"zTXt", data)?)
}

#[test]
fn a_decompression_bomb_in_a_raw_profile_is_stopped_and_ignored() {
    for (name, png) in variants() {
        for (prefix, filler) in [(good_text(6), b' '), (Vec::new(), b'a')] {
            for size in [2usize << 20, 64 << 20] {
                let chunk = zlib_text_chunk(&repeated_zlib(&prefix, filler, size));
                assert!(chunk.len() < 1 << 20);
                unchanged(&png, &chunk, &format!("{name} {size}"));
            }
        }
    }
}

#[test]
fn a_small_padded_raw_profile_still_counts() {
    for (name, png) in variants() {
        let small = zlib_text_chunk(&repeated_zlib(&good_text(6), b' ', 1000));
        assert_eq!(
            pixels(&with_chunk(&png, &small, true)),
            pixels(&with_chunk(&png, &exif_chunk(6), false)),
            "{name}"
        );
    }
}

#[test]
fn a_single_block_bomb_is_cut_off_inside_the_block() {
    let bombs = [
        ("fixed", repeated_zlib(&good_text(6), b' ', 128 << 20)),
        ("dynamic", dynamic_bomb_zlib(1_200_000)),
    ];
    for (name, zlib) in bombs {
        png_profile::INFLATE_PEAK.set(0);
        let data = raw_profile_data(&zlib);
        assert!(data.len() < 1 << 20, "{name}");
        assert_eq!(orientation(&data), None, "{name}");
        let peak = png_profile::INFLATE_PEAK.get();
        assert!(peak > 1 << 20, "{name} {peak}");
        assert!(peak <= png_profile::MAX_TEXT_BYTES + 258, "{name} {peak}");
    }
}

#[test]
fn a_dynamic_block_without_a_bomb_is_read() {
    let zlib = dynamic_bomb_zlib(10);
    assert_eq!(orientation(&raw_profile_data(&zlib)), None);
    png_profile::INFLATE_PEAK.set(0);
    orientation(&raw_profile_data(&zlib));
    assert_eq!(png_profile::INFLATE_PEAK.get(), 1 + 10 * 258);
}

#[test]
fn stored_blocks_past_the_ceiling_are_ignored() {
    let six = Some(image::metadata::Orientation::from_exif(6).unwrap());
    let within = stored_blocks_zlib(&good_text(6), 1 << 19);
    assert_eq!(orientation(&raw_profile_data(&within)), six);
    let beyond = stored_blocks_zlib(&good_text(6), (1 << 20) + 70_000);
    assert_eq!(orientation(&raw_profile_data(&beyond)), None);
}

#[test]
fn only_the_first_raw_profile_chunk_is_read() {
    let png = interlaced_gray_png(7, 5);
    let six = Some(image::metadata::Orientation::from_exif(6).unwrap());
    let unusable = zlib_text_chunk(&repeated_zlib(b"", b'z', 1_000_000));
    let good = text_chunk("zTXt", KEYWORDS[0], &good_text(6));
    let other = text_chunk("zTXt", "Comment", &good_text(3));
    let mut oversize = KEYWORDS[1].as_bytes().to_vec();
    oversize.push(0);
    oversize.resize(MAX_EXIF_BYTES as usize + 1, b'z');

    png_profile::INFLATE_CALLS.set(0);
    let many = with_chunk(&png, &unusable.repeat(200), true);
    assert_eq!(trailing(&many), None);
    assert_eq!(png_profile::INFLATE_CALLS.get(), 1);

    let then_good = with_chunk(&png, &[unusable.clone(), good.clone()].concat(), true);
    assert_eq!(trailing(&then_good), None);
    let big_then_good = [png_chunk(b"tEXt", &oversize), good.clone()].concat();
    assert_eq!(trailing(&with_chunk(&png, &big_then_good, true)), None);
    let other_then_good = with_chunk(&png, &[other, good.clone()].concat(), true);
    assert_eq!(trailing(&other_then_good), six);

    let exif_after = [unusable.repeat(50), exif_chunk(6)].concat();
    assert_eq!(trailing(&with_chunk(&png, &exif_after, true)), six);
    let exif_before = [exif_chunk(1), unusable.repeat(50), good].concat();
    assert_eq!(
        trailing(&with_chunk(&png, &exif_before, true)),
        Some(image::metadata::Orientation::NoTransforms)
    );
}
