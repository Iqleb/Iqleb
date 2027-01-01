use super::support::*;
use super::*;

#[test]
fn rarer_grey_palette_float_and_integer_layouts_decode() {
    let map: Vec<u16> = (0..=u16::MAX)
        .chain((0..=u16::MAX).map(|index| u16::MAX - index))
        .chain((0..=u16::MAX).map(|index| index ^ 0x5a5a))
        .collect();
    let samples = |values: &[i64], width: usize| -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes()[..width].to_vec())
            .collect()
    };
    let halves: Vec<u8> = [0x3400u16, 0x3c00]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    let doubles: Vec<u8> = [0.2f64, 0.4, 1.0]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    let grey = |levels: &[u8]| levels.iter().map(|&level| [level; 3]).collect::<Vec<_>>();
    for (name, page, expected) in [
        (
            "4-bit grey",
            fixture::Page::new(2, 1, vec![0x1f], &[(258, &[4]), (262, &[1])]),
            grey(&[17, 255]),
        ),
        (
            "2-bit grey",
            fixture::Page::new(2, 1, vec![0x70], &[(258, &[2]), (262, &[1])]),
            grey(&[85, 255]),
        ),
        (
            "16-bit palette",
            fixture::Page::new(
                2,
                1,
                samples(&[1, 65535], 2),
                &[(258, &[16]), (262, &[3]), (320, &map)],
            ),
            vec![[0, 255, 90], [255, 0, 165]],
        ),
        (
            "16-bit float grey",
            fixture::Page::new(2, 1, halves, &[(258, &[16]), (262, &[1]), (339, &[3])]),
            grey(&[64, 255]),
        ),
        (
            "64-bit float RGB",
            fixture::Page::new(
                1,
                1,
                doubles,
                &[
                    (258, &[64, 64, 64]),
                    (262, &[2]),
                    (277, &[3]),
                    (339, &[3, 3, 3]),
                ],
            ),
            vec![[51, 102, 255]],
        ),
        (
            "signed 8-bit grey",
            fixture::Page::new(
                2,
                1,
                samples(&[-5, 100], 1),
                &[(258, &[8]), (262, &[1]), (339, &[2])],
            ),
            grey(&[0, 100]),
        ),
        (
            "signed 16-bit grey",
            fixture::Page::new(
                2,
                1,
                samples(&[-300, 25_700], 2),
                &[(258, &[16]), (262, &[1]), (339, &[2])],
            ),
            grey(&[0, 100]),
        ),
        (
            "signed 32-bit grey",
            fixture::Page::new(
                2,
                1,
                samples(&[-1, 51_400], 4),
                &[(258, &[32]), (262, &[1]), (339, &[2])],
            ),
            grey(&[0, 200]),
        ),
        (
            "unsigned 32-bit grey",
            fixture::Page::new(
                2,
                1,
                samples(&[12_850, 70_000], 4),
                &[(258, &[32]), (262, &[1])],
            ),
            grey(&[50, 255]),
        ),
    ] {
        let (_dir, path) = write_fixture(&fixture::build(&[page]).0, "layout.tiff");
        let (_, _, rgba) = decode_page(&path, 0)
            .unwrap_or_else(|error| panic!("{name}: {error}"))
            .to_rgba8();
        let expected: Vec<u8> = expected
            .into_iter()
            .flat_map(|[r, g, b]| [r, g, b, 255])
            .collect();
        assert_eq!(rgba, expected, "{name}");
    }
}

fn wide_colour_page(samples: u16, sample_format: Option<u16>, extra: &[u16]) -> Vec<u8> {
    let bits = [32u16; 4];
    let formats = [sample_format.unwrap_or(1); 4];
    let count = [samples];
    let mut tags: Vec<(u16, &[u16])> =
        vec![(258, &bits[..samples as usize]), (262, &[2]), (277, &count)];
    if sample_format.is_some() {
        tags.push((339, &formats[..samples as usize]));
    }
    if !extra.is_empty() {
        tags.push((338, extra));
    }
    let pixels = [0u32, 1000, 1 << 31, u32::MAX]
        .iter()
        .cycle()
        .take(samples as usize * 2)
        .flat_map(|value| value.to_le_bytes())
        .collect();
    fixture::build(&[fixture::Page::new(2, 1, pixels, &tags)]).0
}

#[test]
fn unsigned_32_bit_integer_colour_pages_are_refused() {
    for format in [None, Some(1)] {
        for (samples, extra) in [(3, &[][..]), (4, &[2][..]), (4, &[1][..]), (4, &[][..])] {
            let (_dir, path) =
                write_fixture(&wide_colour_page(samples, format, extra), "wide.tiff");
            let error = crate::decode_from_path(&path).err().unwrap();
            assert!(
                matches!(&error, ImageError::UnsupportedTiffPage { page: 1, variant, .. } if variant == "Unhandled TIFF sample format 1 for 32 bits"),
                "{format:?} {samples} {extra:?}: {error}"
            );
        }
    }
}

#[test]
fn signed_32_bit_integer_colour_pages_stay_refused_and_float_pages_still_decode() {
    for samples in [3, 4] {
        let (_dir, path) = write_fixture(&wide_colour_page(samples, Some(2), &[]), "signed.tiff");
        let error = crate::decode_from_path(&path).err().unwrap();
        assert!(
            matches!(error, ImageError::UnsupportedTiffPage { .. }),
            "{samples}: {error}"
        );
    }
    let (_dir, path) = write_fixture(&wide_colour_page(3, Some(3), &[]), "float.tiff");
    assert!(crate::decode_from_path(&path).is_ok());
}

#[test]
fn unsigned_32_and_64_bit_grey_stored_as_white_is_zero_is_refused_by_name() {
    for bits in [32u16, 64] {
        let page = |photometric: u16| {
            let pixels = [12_850u64, 70_000]
                .iter()
                .flat_map(|value| value.to_le_bytes()[..usize::from(bits / 8)].to_vec())
                .collect();
            let tags: [(u16, &[u16]); 2] = [(258, &[bits]), (262, &[photometric])];
            fixture::build(&[fixture::Page::new(2, 1, pixels, &tags)]).0
        };
        assert_refused_everywhere(
            &page(0),
            &format!("WhiteIsZero with {bits}-bit integer samples is unsupported"),
        );
        let (_dir, path) = write_fixture(&page(1), "black.tiff");
        let image = crate::decode_from_path(&path).unwrap();
        assert_eq!(image.inner().to_luma16().into_raw(), vec![12_850, 65_535]);
    }
}
