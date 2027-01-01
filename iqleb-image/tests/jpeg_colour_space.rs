#[path = "support/jpeg_colour.rs"]
mod jpeg_colour;

use iqleb_image::{decode_from_path, read_header_from_memory};
use jpeg_colour::{
    adobe, assert_different, assert_same, pixels, JFIF, RAW_SAMPLES, RAW_SAMPLES_FOUR,
};

const CHROMA_PLANE: &[u8] = include_bytes!("support/chroma_plane.jpg");

fn marked(base: &[u8], jfif: bool, transform: Option<u8>, ids: &[u8]) -> Vec<u8> {
    let mut bytes = base[..2].to_vec();
    if jfif {
        bytes.extend(JFIF);
    }
    if let Some(transform) = transform {
        bytes.extend(adobe(transform));
    }
    let mut at = 2;
    while base[at + 1] != 0xDA {
        let length = usize::from(u16::from_be_bytes([base[at + 2], base[at + 3]]));
        let mut segment = base[at..at + 2 + length].to_vec();
        if segment[1] == 0xC0 {
            for (slot, id) in ids.iter().enumerate() {
                segment[10 + 3 * slot] = *id;
            }
        }
        bytes.extend(segment);
        at += 2 + length;
    }
    let mut scan = base[at..].to_vec();
    for (slot, id) in ids.iter().enumerate() {
        scan[5 + 2 * slot] = *id;
    }
    bytes.extend(scan);
    bytes
}

fn libjpeg_reads_rgb(jfif: bool, transform: Option<u8>, ids: [u8; 3]) -> bool {
    !jfif
        && match transform {
            Some(transform) => transform == 0,
            None => &ids == b"RGB",
        }
}

#[test]
fn three_components_read_in_the_colour_space_libjpeg_chooses() {
    let as_ycbcr = pixels(&marked(RAW_SAMPLES, false, None, &[1, 2, 3]));
    let as_rgb = pixels(&marked(RAW_SAMPLES, false, Some(0), &[1, 2, 3]));
    assert_different(&as_ycbcr, &as_rgb);
    for jfif in [false, true] {
        for transform in [None, Some(0), Some(1), Some(2), Some(3), Some(255)] {
            for ids in [[1, 2, 3], *b"RGB", [0, 1, 2], [7, 8, 9]] {
                let expected = if libjpeg_reads_rgb(jfif, transform, ids) {
                    &as_rgb
                } else {
                    &as_ycbcr
                };
                let found = pixels(&marked(RAW_SAMPLES, jfif, transform, &ids));
                assert_same(
                    &found,
                    expected,
                    &format!("jfif {jfif} adobe {transform:?} ids {ids:?}"),
                );
            }
        }
    }
}

#[test]
fn four_components_without_a_ycck_transform_are_cmyk_and_any_other_adobe_value_is_ycck() {
    let cmyk = pixels(&marked(RAW_SAMPLES_FOUR, false, None, &[1, 2, 3, 4]));
    let ycck = pixels(&marked(RAW_SAMPLES_FOUR, false, Some(2), &[1, 2, 3, 4]));
    assert_different(&cmyk, &ycck);
    for jfif in [false, true] {
        for (transform, expected) in [
            (None, &cmyk),
            (Some(0), &cmyk),
            (Some(1), &ycck),
            (Some(2), &ycck),
            (Some(3), &ycck),
            (Some(255), &ycck),
        ] {
            let found = pixels(&marked(RAW_SAMPLES_FOUR, jfif, transform, &[1, 2, 3, 4]));
            assert_same(
                &found,
                expected,
                &format!("jfif {jfif} adobe {transform:?}"),
            );
        }
    }
}

#[test]
fn component_ids_do_not_change_a_four_component_reading() {
    let cmyk = pixels(&marked(RAW_SAMPLES_FOUR, false, None, &[1, 2, 3, 4]));
    let renamed = pixels(&marked(RAW_SAMPLES_FOUR, false, None, b"CMYK"));
    assert_same(&renamed, &cmyk, "ids C,M,Y,K");
}

#[test]
fn an_adobe_transform_above_two_reads_through_the_header_and_the_file_route() {
    let dir = tempfile::tempdir().unwrap();
    for (base, ids) in [
        (RAW_SAMPLES, &[1, 2, 3][..]),
        (RAW_SAMPLES_FOUR, &[1, 2, 3, 4][..]),
    ] {
        let bytes = marked(base, false, Some(3), ids);
        let header = read_header_from_memory(&bytes).unwrap();
        assert_eq!((header.width, header.height), (24, 16));
        let path = dir.path().join("adobe3.jpg");
        std::fs::write(&path, &bytes).unwrap();
        let from_file = decode_from_path(&path).unwrap().to_rgba8().2;
        assert_same(&from_file, &pixels(&bytes), "file route");
    }
}

fn fix(value: f64) -> i32 {
    (value * 65536.0 + 0.5) as i32
}

fn libjpeg_ycbcr_to_rgb(sample: &[u8]) -> [u8; 3] {
    let y = i32::from(sample[0]);
    let cb = i32::from(sample[1]) - 128;
    let cr = i32::from(sample[2]) - 128;
    let half = 1 << 15;
    let red = y + ((fix(1.402) * cr + half) >> 16);
    let green = y + ((-fix(0.34414) * cb - fix(0.71414) * cr + half) >> 16);
    let blue = y + ((fix(1.772) * cb + half) >> 16);
    [red, green, blue].map(|channel| channel.clamp(0, 255) as u8)
}

fn assert_libjpeg_tables(base: &[u8]) {
    let samples = pixels(&marked(base, false, Some(0), &[1, 2, 3]));
    let found = pixels(&marked(base, false, Some(1), b"RGB"));
    let expected: Vec<u8> = samples
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|sample| {
            let [red, green, blue] = libjpeg_ycbcr_to_rgb(sample);
            [red, green, blue, 255]
        })
        .collect();
    assert!(found == expected);
    assert!(expected
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[..3].contains(&0)));
    assert!(expected
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[..3].contains(&255)));
}

#[test]
fn ycbcr_samples_returned_as_rgb_convert_with_the_libjpeg_tables() {
    assert_libjpeg_tables(RAW_SAMPLES);
}

#[test]
fn every_chroma_pair_converts_with_the_libjpeg_tables() {
    assert_libjpeg_tables(CHROMA_PLANE);
}
