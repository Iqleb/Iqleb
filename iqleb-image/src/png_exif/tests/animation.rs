use super::fixture_helpers::*;
use super::*;

fn animation(frames: usize) -> Vec<u8> {
    fixture::apng_with_disposals(1, 1, &vec![([0, 0, 1, 1], 0, 0, [9, 9, 9, 255]); frames])
}

#[test]
fn an_animation_trailing_orientation_does_not_depend_on_its_frame_count() {
    let six = image::metadata::Orientation::from_exif(6);
    for frames in [2047, 2048, 3000, 10_000, 100_000] {
        let png = animation(frames);
        let after = with_chunk(&png, &exif_chunk(6), true);
        assert_eq!(trailing(&after), six, "{frames} frames at the end");
        let middle = png
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == b"fcTL")
            .nth(frames / 2)
            .unwrap()
            .0
            - 4;
        let between = [&png[..middle], &exif_chunk(6), &png[middle..]].concat();
        assert_eq!(trailing(&between), six, "{frames} frames in the middle");
    }
}

#[test]
fn an_animation_declaring_few_frames_cannot_spend_unbounded_chunks() {
    let png = animation(3);
    for (kind, body) in [(b"fcTL", &[][..]), (b"fdAT", &[]), (b"fdAT", &[0; 4])] {
        let filler = png_chunk(kind, body).repeat(100_000);
        let padded = with_chunk(&png, &[filler, exif_chunk(6)].concat(), true);
        assert_eq!(trailing(&padded), None);
    }
}

fn declared_animation(width: u32, height: u32, frames: u32) -> Vec<u8> {
    let ihdr = [
        &width.to_be_bytes()[..],
        &height.to_be_bytes(),
        &[8, 6, 0, 0, 0],
    ]
    .concat();
    let actl = [&frames.to_be_bytes()[..], &0u32.to_be_bytes()].concat();
    let mut png = [
        SIGNATURE.to_vec(),
        png_chunk(b"IHDR", &ihdr),
        png_chunk(b"acTL", &actl),
        png_chunk(b"IDAT", &[0]),
    ]
    .concat();
    for frame in 0..frames {
        png.extend(png_chunk(b"fcTL", &[0; 26]));
        png.extend(png_chunk(b"fdAT", &frame.to_be_bytes().repeat(2)));
    }
    png.extend(exif_chunk(6));
    png
}

#[test]
fn the_free_frame_control_allowance_stops_at_the_animation_pixel_ceiling() {
    let six = image::metadata::Orientation::from_exif(6);
    assert_eq!(trailing(&declared_animation(4, 2, 5000)), six);
    assert_eq!(trailing(&declared_animation(20_000, 20_000, 5000)), None);
}

#[test]
fn a_still_image_cannot_spend_unbounded_animation_chunks() {
    let png = interlaced_gray_png(7, 5);
    let filler = png_chunk(b"fdAT", &[0; 5]).repeat(100_000);
    let padded = with_chunk(&png, &[filler, exif_chunk(6)].concat(), true);
    assert_eq!(trailing(&padded), None);
}

fn split_fdat(png: &[u8], size: usize) -> Vec<u8> {
    let mut out = png[..8].to_vec();
    let mut at = 8;
    let mut sequence = 0u32;
    while at + 12 <= png.len() {
        let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        let kind = &png[at + 4..at + 8];
        let data = &png[at + 8..at + 8 + length];
        match kind {
            b"fcTL" => {
                let body = [&sequence.to_be_bytes()[..], &data[4..]].concat();
                out.extend(png_chunk(b"fcTL", &body));
                sequence += 1;
            }
            b"fdAT" => {
                for piece in data[4..].chunks(size) {
                    let body = [&sequence.to_be_bytes()[..], piece].concat();
                    out.extend(png_chunk(b"fdAT", &body));
                    sequence += 1;
                }
            }
            _ => out.extend_from_slice(&png[at..at + length + 12]),
        }
        at += length + 12;
    }
    out
}

#[test]
fn an_animation_frame_stored_in_many_data_chunks_keeps_its_trailing_orientation() {
    let six = image::metadata::Orientation::from_exif(6);
    for frames in [3, 1000] {
        let split = split_fdat(&animation(frames), 1);
        assert!(split.windows(4).filter(|w| w == b"fdAT").count() > 4096 || frames < 1000);
        let after = with_chunk(&split, &exif_chunk(6), true);
        assert_eq!(trailing(&after), six, "{frames} frames");
    }
    let after = with_chunk(&split_fdat(&animation(1000), 1), &exif_chunk(6), true);
    let (width, height, _) = pixels(&after);
    assert_eq!((width, height), (1, 1));
    assert!(read_header_from_memory(&after).unwrap().reoriented);
    assert_eq!(
        pixels(&after),
        pixels(&with_chunk(&animation(1000), &exif_chunk(6), true))
    );
}

#[test]
fn a_long_run_of_image_data_chunks_is_walked_to_its_end() {
    let png = interlaced_gray_png(31, 23);
    for size in [1, 3, 7] {
        let split = split_idat(&png, size);
        assert_eq!(pixels(&split), pixels(&png));
        let after = with_chunk(&split, &exif_chunk(6), true);
        assert_ne!(pixels(&after), pixels(&png), "{size}");
        assert_eq!(
            pixels(&after),
            pixels(&with_chunk(&png, &exif_chunk(6), true)),
            "{size}"
        );
    }
}
