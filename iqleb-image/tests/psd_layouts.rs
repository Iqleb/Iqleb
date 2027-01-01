#[path = "support/psd_builder.rs"]
#[allow(dead_code)]
mod psd_builder;

use iqleb_image::{decode_from_path, ColorType};
use psd_builder::{
    icc, layer_count, packbits_literal, resource, rle, tagged_layer_count, write, zlib, Psd,
};

const PLANES: [u8; 12] = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120];

fn rgba(psd: &Psd) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let decoded = decode_from_path(&psd.write(&dir, "a.psd")).unwrap();
    decoded.to_rgba8().2
}

#[test]
fn raw_rle_and_zip_composites_decode_to_the_same_pixels() {
    let expected = vec![
        10, 50, 90, 255, 20, 60, 100, 255, 30, 70, 110, 255, 40, 80, 120, 255,
    ];
    let raw = Psd::rgb(2, 2, &PLANES);
    assert_eq!(rgba(&raw), expected);
    let rows: Vec<Vec<u8>> = PLANES.chunks(2).map(packbits_literal).collect();
    let packed = Psd {
        compression: 1,
        data: rle(false, &rows),
        ..Psd::rgb(2, 2, &[])
    };
    assert_eq!(rgba(&packed), expected);
    let zipped = Psd {
        compression: 2,
        data: zlib(&PLANES),
        ..Psd::rgb(2, 2, &[])
    };
    assert_eq!(rgba(&zipped), expected);
    let deltas: Vec<u8> = PLANES
        .chunks(2)
        .flat_map(|row| [row[0], row[1].wrapping_sub(row[0])])
        .collect();
    let predicted = Psd {
        compression: 3,
        data: zlib(&deltas),
        ..Psd::rgb(2, 2, &[])
    };
    assert_eq!(rgba(&predicted), expected);
}

#[test]
fn sixteen_bit_prediction_runs_on_big_endian_words() {
    let samples: [u16; 6] = [1000, 65535, 2, 300, 40000, 7];
    let mut deltas = Vec::new();
    for row in samples.chunks(2) {
        deltas.extend_from_slice(&row[0].to_be_bytes());
        deltas.extend_from_slice(&row[1].wrapping_sub(row[0]).to_be_bytes());
    }
    let psd = Psd {
        depth: 16,
        compression: 3,
        data: zlib(&deltas),
        ..Psd::rgb(2, 1, &[])
    };
    let dir = tempfile::tempdir().unwrap();
    let decoded = decode_from_path(&psd.write(&dir, "a.psd")).unwrap();
    assert_eq!(decoded.color_type(), ColorType::Rgb16);
    let raw = Psd {
        depth: 16,
        data: samples.iter().flat_map(|s| s.to_be_bytes()).collect(),
        ..Psd::rgb(2, 1, &[])
    };
    let plain = decode_from_path(&raw.write(&dir, "b.psd")).unwrap();
    assert_eq!(decoded.to_rgba8(), plain.to_rgba8());
    assert_eq!(plain.to_rgba8().2, vec![4, 0, 156, 255, 255, 1, 0, 255]);
}

#[test]
fn psb_reads_wide_lengths_and_four_byte_row_counts() {
    let rows: Vec<Vec<u8>> = PLANES.chunks(2).map(packbits_literal).collect();
    let psd = Psd {
        large: true,
        compression: 1,
        layers: layer_count(true, 1),
        data: rle(true, &rows),
        ..Psd::rgb(2, 2, &[])
    };
    let dir = tempfile::tempdir().unwrap();
    let decoded = decode_from_path(&psd.write(&dir, "a.psb")).unwrap();
    assert_eq!(decoded.to_rgba8().2[..4], [10, 50, 90, 255]);
}

#[test]
fn an_extra_channel_is_alpha_only_when_the_layer_count_is_negative() {
    let planes = [200, 100, 50, 128];
    let selection = Psd {
        channels: 4,
        ..Psd::rgb(1, 1, &planes)
    };
    assert_eq!(rgba(&selection), vec![200, 100, 50, 255]);
    let merged = Psd {
        channels: 4,
        layers: layer_count(false, -1),
        ..Psd::rgb(1, 1, &planes)
    };
    assert_eq!(rgba(&merged), vec![145, 0, 0, 128]);
    let tagged = Psd {
        channels: 4,
        layers: tagged_layer_count(false, b"Lr16", -2),
        ..Psd::rgb(1, 1, &planes)
    };
    assert_eq!(rgba(&tagged), vec![145, 0, 0, 128]);
}

#[test]
fn cmyk_converts_with_the_fixed_formula_on_inverted_samples() {
    let cmyk = Psd {
        channels: 4,
        mode: 4,
        resources: resource(1039, &icc(b"CMYK")),
        ..Psd::rgb(1, 1, &[255, 128, 0, 200])
    };
    let dir = tempfile::tempdir().unwrap();
    let decoded = decode_from_path(&cmyk.write(&dir, "a.psd")).unwrap();
    assert_eq!(decoded.to_rgba8().2, vec![200, 100, 0, 255]);
    assert_eq!(decoded.converted_from(), Some("CMYK"));
    assert_eq!(decoded.icc_profile(), None);
    let with_alpha = Psd {
        channels: 5,
        mode: 4,
        layers: layer_count(false, -1),
        ..Psd::rgb(1, 1, &[255, 255, 255, 255, 0])
    };
    assert_eq!(rgba(&with_alpha), vec![255, 255, 255, 0]);
}

#[test]
fn indexed_reads_the_palette_and_its_transparent_entry() {
    let mut palette = vec![0u8; 768];
    palette[3] = 9;
    palette[256 + 3] = 8;
    palette[512 + 3] = 7;
    let psd = Psd {
        channels: 1,
        mode: 2,
        colour_data: palette,
        resources: resource(1047, &[0, 3]),
        ..Psd::rgb(2, 1, &[3, 0])
    };
    let dir = tempfile::tempdir().unwrap();
    let decoded = decode_from_path(&psd.write(&dir, "a.psd")).unwrap();
    assert_eq!(decoded.color_type(), ColorType::Rgba8);
    assert_eq!(decoded.to_rgba8().2, vec![9, 8, 7, 0, 0, 0, 0, 255]);
}

#[test]
fn a_grey_profile_and_padded_resource_names_are_read() {
    let mut named = b"8BIM".to_vec();
    named.extend_from_slice(&1005u16.to_be_bytes());
    named.extend_from_slice(&[3, b'a', b'b', b'c']);
    named.extend_from_slice(&3u32.to_be_bytes());
    named.extend_from_slice(&[1, 2, 3, 0]);
    named.extend_from_slice(&resource(1039, &icc(b"GRAY")));
    let psd = Psd {
        channels: 1,
        mode: 1,
        resources: named,
        ..Psd::rgb(1, 1, &[77])
    };
    let dir = tempfile::tempdir().unwrap();
    let decoded = decode_from_path(&psd.write(&dir, "a.psd")).unwrap();
    assert_eq!(decoded.color_type(), ColorType::L8);
    assert_eq!(&decoded.icc_profile().unwrap()[16..20], b"GRAY");
    assert_eq!(decoded.resolution(), None);
    let bytes = std::fs::read(dir.path().join("a.psd")).unwrap();
    assert!(decode_from_path(&write(&dir, "b.PSD", &bytes)).is_ok());
}

#[test]
fn greyscale_with_merged_transparency_keeps_its_alpha_at_both_depths() {
    let narrow = Psd {
        channels: 2,
        mode: 1,
        layers: layer_count(false, -1),
        ..Psd::rgb(1, 1, &[200, 255])
    };
    let dir = tempfile::tempdir().unwrap();
    let decoded = decode_from_path(&narrow.write(&dir, "a.psd")).unwrap();
    assert_eq!(decoded.color_type(), ColorType::La8);
    assert_eq!(decoded.to_rgba8().2, vec![200, 200, 200, 255]);
    let wide = Psd {
        channels: 2,
        mode: 1,
        depth: 16,
        layers: layer_count(false, -1),
        ..Psd::rgb(1, 1, &[0x80, 0x00, 0xff, 0xff])
    };
    let decoded = decode_from_path(&wide.write(&dir, "b.psd")).unwrap();
    assert_eq!(decoded.color_type(), ColorType::La16);
    assert_eq!(decoded.to_rgba8().2, vec![128, 128, 128, 255]);
}

#[test]
fn the_layer_count_is_found_past_layer_records_a_global_mask_and_padding() {
    let mut layers = 6u32.to_be_bytes().to_vec();
    layers.extend_from_slice(&1i16.to_be_bytes());
    layers.extend_from_slice(&[0xee; 4]);
    layers.extend_from_slice(&4u32.to_be_bytes());
    layers.extend_from_slice(&[0xdd; 4]);
    layers.extend_from_slice(b"8BIMLr16");
    layers.extend_from_slice(&2u32.to_be_bytes());
    layers.extend_from_slice(&(-1i16).to_be_bytes());
    layers.extend_from_slice(&[0; 12]);
    let psd = Psd {
        channels: 4,
        layers,
        ..Psd::rgb(1, 1, &[200, 100, 50, 128])
    };
    assert_eq!(rgba(&psd), vec![145, 0, 0, 128]);
}
