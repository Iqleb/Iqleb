#[path = "support/psd_builder.rs"]
#[allow(dead_code)]
mod psd_builder;

use iqleb_image::{decode_from_path, ColorType, DecodedImage, ImageError};
use psd_builder::{icc, layer_count, packbits_literal, resource, rle, write, Psd};

fn decode(psd: &Psd) -> Result<DecodedImage, ImageError> {
    let dir = tempfile::tempdir().unwrap();
    decode_from_path(&psd.write(&dir, "a.psd"))
}

fn decode_bytes(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    let dir = tempfile::tempdir().unwrap();
    decode_from_path(&write(&dir, "a.psd", bytes))
}

fn pixel() -> Psd {
    Psd::rgb(1, 1, &[1, 2, 3])
}

fn four_channels(layers: Vec<u8>) -> Psd {
    Psd {
        channels: 4,
        layers,
        ..Psd::rgb(1, 1, &[200, 100, 50, 128])
    }
}

fn tagged(blocks: &[(&[u8; 4], Vec<u8>)], padding: &[u8]) -> Vec<u8> {
    let mut out = 0u32.to_be_bytes().to_vec();
    out.extend_from_slice(&0u32.to_be_bytes());
    for (key, data) in blocks {
        out.extend_from_slice(b"8BIM");
        out.extend_from_slice(*key);
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(data);
    }
    out.extend_from_slice(padding);
    out
}

#[test]
fn rle_skips_the_row_lengths_of_channels_it_does_not_decode() {
    let rows: Vec<Vec<u8>> = [[1u8], [2], [3], [4]]
        .iter()
        .map(|row| packbits_literal(row))
        .collect();
    let psd = Psd {
        channels: 4,
        compression: 1,
        data: rle(false, &rows),
        ..Psd::rgb(1, 1, &[])
    };
    assert_eq!(decode(&psd).unwrap().to_rgba8().2, [1, 2, 3, 255]);
}

#[test]
fn rle_row_lengths_above_255_are_read_as_whole_words() {
    let planes: Vec<u8> = (0..900u32).map(|i| (i % 251) as u8).collect();
    let rows: Vec<Vec<u8>> = planes.chunks(300).map(packbits_literal).collect();
    assert!(rows[0].len() > 255);
    let psd = Psd {
        compression: 1,
        data: rle(false, &rows),
        ..Psd::rgb(300, 1, &[])
    };
    let raw = Psd::rgb(300, 1, &planes);
    assert_eq!(
        decode(&psd).unwrap().to_rgba8(),
        decode(&raw).unwrap().to_rgba8()
    );
}

#[test]
fn a_repeat_code_without_its_byte_is_damage() {
    let psd = Psd {
        compression: 1,
        data: rle(false, &[vec![0, 1], vec![0, 2], vec![0xff]]),
        ..Psd::rgb(1, 1, &[])
    };
    assert!(matches!(decode(&psd), Err(ImageError::InvalidPsd { .. })));
}

#[test]
fn a_palette_one_byte_short_is_refused_and_a_longer_one_is_read() {
    let indexed = |palette: Vec<u8>| Psd {
        channels: 1,
        mode: 2,
        colour_data: palette,
        ..Psd::rgb(1, 1, &[0])
    };
    let mut short = vec![0u8; 767];
    short[0] = 9;
    assert!(matches!(
        decode(&indexed(short)),
        Err(ImageError::InvalidPsd { reason, .. }) if reason.contains("palette")
    ));
    let mut long = vec![0xffu8; 770];
    long[..768].fill(0);
    long[0] = 9;
    assert_eq!(decode(&indexed(long)).unwrap().to_rgba8().2, [9, 0, 0, 255]);
}

#[test]
fn colour_mode_data_of_an_rgb_file_is_stepped_over() {
    let psd = Psd {
        colour_data: vec![0xaa; 6],
        ..pixel()
    };
    assert_eq!(decode(&psd).unwrap().to_rgba8().2, [1, 2, 3, 255]);
}

#[test]
fn resource_sizes_are_read_only_at_their_thresholds() {
    let mut profile = icc(b"RGB ");
    profile.resize(iqleb_image::guard::MAX_ICC_PROFILE_BYTES, 0);
    let declared = (profile.len() as u32).to_be_bytes();
    profile[..4].copy_from_slice(&declared);
    let carried = decode(&Psd {
        resources: resource(1039, &profile),
        ..pixel()
    })
    .unwrap();
    assert_eq!(carried.icc_profile().map(<[u8]>::len), Some(profile.len()));
    let five = decode(&Psd {
        resources: resource(1057, &[0, 0, 0, 1, 0]),
        ..pixel()
    });
    assert!(matches!(five, Err(ImageError::UnsupportedPsd { .. })));
    let four = decode(&Psd {
        resources: resource(1057, &[0, 0, 0, 1]),
        ..pixel()
    });
    assert!(four.is_ok());
    let mut palette = vec![0u8; 768];
    palette[0] = 9;
    let one_byte_index = decode(&Psd {
        channels: 1,
        mode: 2,
        colour_data: palette,
        resources: resource(1047, &[0]),
        ..Psd::rgb(1, 1, &[0])
    })
    .unwrap();
    assert_eq!(one_byte_index.color_type(), ColorType::Rgb8);
}

#[test]
fn unknown_resource_signatures_end_the_walk_without_reading_on() {
    let mut resources = resource(1005, &[1, 2, 3, 4]);
    resources.extend_from_slice(b"MeSa");
    resources.extend_from_slice(&[0xff; 12]);
    let psd = Psd {
        resources,
        ..pixel()
    };
    assert_eq!(decode(&psd).unwrap().to_rgba8().2, [1, 2, 3, 255]);
}

#[test]
fn only_a_negative_count_in_a_layer_block_means_merged_transparency() {
    let opaque = [200, 100, 50, 255];
    assert_eq!(
        decode(&four_channels(layer_count(false, 0)))
            .unwrap()
            .to_rgba8()
            .2,
        opaque
    );
    for count in [0i16, 2] {
        let positive = tagged(&[(b"Lr16", count.to_be_bytes().to_vec())], &[]);
        assert_eq!(
            decode(&four_channels(positive)).unwrap().to_rgba8().2,
            opaque
        );
    }
    let other_key = tagged(&[(b"lnsr", vec![0xff, 0xff, 0, 0])], &[]);
    assert_eq!(
        decode(&four_channels(other_key)).unwrap().to_rgba8().2,
        opaque
    );
    let second = tagged(
        &[
            (b"lnsr", vec![0xff, 0xff, 0, 0]),
            (b"Lr32", (-1i16).to_be_bytes().to_vec()),
        ],
        &[0xff; 12],
    );
    assert_eq!(
        decode(&four_channels(second)).unwrap().to_rgba8().2,
        [145, 0, 0, 128]
    );
    let three_channels = Psd {
        layers: layer_count(false, -1),
        ..pixel()
    };
    assert_eq!(
        decode(&three_channels).unwrap().color_type(),
        ColorType::Rgb8
    );
}

#[test]
fn the_composite_needs_its_two_byte_compression_word() {
    let mut bytes = pixel().bytes();
    bytes.truncate(bytes.len() - 3);
    assert!(matches!(
        decode_bytes(&bytes),
        Err(ImageError::InvalidPsd { reason, .. }) if reason.contains("ends early")
    ));
    bytes.truncate(bytes.len() - 1);
    assert!(matches!(
        decode_bytes(&bytes),
        Err(ImageError::UnsupportedPsd { reason, .. }) if reason.contains("no flattened composite")
    ));
}

#[test]
fn a_compressed_row_longer_than_any_width_allows_is_refused_before_it_is_read() {
    let mut psd = Psd {
        large: true,
        compression: 1,
        ..Psd::rgb(1, 1, &[])
    };
    let mut counts = Vec::new();
    for count in [140_000u32, 2, 2] {
        counts.extend_from_slice(&count.to_be_bytes());
    }
    counts.resize(counts.len() + 140_004, 0);
    psd.data = counts;
    assert!(matches!(
        decode(&psd),
        Err(ImageError::InvalidPsd { reason, .. }) if reason.contains("longer than any row width")
    ));
}
