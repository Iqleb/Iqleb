use super::*;

fn tiled_planar(
    width: u32,
    height: u32,
    samples: u16,
    bits: u16,
    tile: u32,
    extra: Option<u16>,
) -> Vec<u8> {
    let bytes = u32::from(bits / 8);
    let tiles_per_plane = width.div_ceil(tile) * height.div_ceil(tile);
    let tile_bytes = tile * tile * bytes;
    let count = tiles_per_plane * u32::from(samples);
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    out.extend((0..count * tile_bytes).map(|index| (index * 37 % 251) as u8));
    let arrays_at = out.len() as u32;
    for index in 0..count {
        out.extend_from_slice(&(8 + index * tile_bytes).to_le_bytes());
    }
    for _ in 0..count {
        out.extend_from_slice(&tile_bytes.to_le_bytes());
    }
    let bits_at = out.len() as u32;
    for _ in 0..samples {
        out.extend_from_slice(&bits.to_le_bytes());
    }
    let mut entries: Vec<(u16, u16, u32, u32)> = vec![
        (256, 4, 1, width),
        (257, 4, 1, height),
        (
            258,
            3,
            u32::from(samples),
            if samples == 2 {
                u32::from(bits) * 65537
            } else {
                bits_at
            },
        ),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (277, 3, 1, u32::from(samples)),
        (284, 3, 1, 2),
        (322, 4, 1, tile),
        (323, 4, 1, tile),
        (324, 4, count, arrays_at),
        (325, 4, count, arrays_at + 4 * count),
    ];
    if let Some(extra) = extra {
        entries.push((338, 3, 1, u32::from(extra)));
    }
    fixture::with_directory(out, entries)
}

fn assert_refused(bytes: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("planar.tif");
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(page_count(&path).unwrap(), 1);
    match decode_page(&path, 0) {
        Err(ImageError::UnsupportedTiffPage { page, variant, .. }) => {
            assert_eq!(page, 1);
            assert!(variant.contains("separate planes"), "{variant}");
        }
        other => panic!("expected a refused page, got {:?}", other.map(|_| ())),
    }
}

#[test]
fn tiled_separate_plane_pages_are_refused_not_panics() {
    for (width, height, samples, bits, tile, extra) in [
        (97, 61, 3, 8, 32, None),
        (97, 61, 3, 16, 16, None),
        (5, 3, 4, 8, 16, Some(2)),
        (16, 16, 3, 8, 16, None),
        (1, 1, 3, 8, 16, None),
        (40, 33, 2, 16, 16, Some(2)),
        (33, 1, 3, 8, 16, None),
    ] {
        assert_refused(&tiled_planar(width, height, samples, bits, tile, extra));
    }
}
