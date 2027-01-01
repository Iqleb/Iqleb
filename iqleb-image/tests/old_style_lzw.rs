use iqleb_image::{decode_from_memory, decode_from_path};

fn tiff(data: &[u8], layout: &[(u16, u16, u32)]) -> Vec<u8> {
    let mut entries = vec![
        (256, 3, 4),
        (257, 3, 4),
        (258, 3, 8),
        (259, 3, 5),
        (262, 3, 1),
        (277, 3, 1),
    ];
    entries.extend(layout);
    entries.sort();
    let data_at = 8 + 2 + 12 * entries.len() as u32 + 4;
    let mut bytes = b"II*\0".to_vec();
    bytes.extend(8u32.to_le_bytes());
    bytes.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, value) in entries {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(kind.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        let value = if tag == 273 || tag == 324 {
            data_at
        } else {
            value
        };
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend([0; 4]);
    bytes.extend(data);
    bytes
}

fn stripped(strip: &[u8]) -> Vec<u8> {
    tiff(
        strip,
        &[(273, 4, 0), (278, 3, 4), (279, 4, strip.len() as u32)],
    )
}

fn tiled(tile: &[u8]) -> Vec<u8> {
    let count = tile.len() as u32;
    tiff(
        tile,
        &[(322, 3, 16), (323, 3, 16), (324, 4, 0), (325, 4, count)],
    )
}

#[test]
fn an_old_style_lzw_strip_is_named_as_a_variant_not_called_damaged() {
    let dir = tempfile::tempdir().unwrap();
    for strip in [[0u8, 1, 2, 3, 4, 5, 6, 7], [0, 3, 2, 3, 4, 5, 6, 7]] {
        let bytes = stripped(&strip);
        let path = dir.path().join("old.tif");
        std::fs::write(&path, &bytes).unwrap();
        for text in [
            decode_from_path(&path).unwrap_err().to_string(),
            decode_from_memory(&bytes).unwrap_err().to_string(),
        ] {
            assert!(
                text.contains("page 1 uses a TIFF variant Iqleb can't read (old-style LZW)"),
                "{text}"
            );
            assert!(!text.contains("isn't a valid"), "{text}");
        }
    }
}

#[test]
fn a_damaged_new_style_lzw_strip_keeps_the_invalid_wording() {
    let dir = tempfile::tempdir().unwrap();
    for strip in [
        [0xFFu8; 8],
        [1, 0, 2, 3, 4, 5, 6, 7],
        [0x80, 0x03, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
    ] {
        let path = dir.path().join("damaged.tif");
        std::fs::write(&path, stripped(&strip)).unwrap();
        let text = decode_from_path(&path).unwrap_err().to_string();
        assert!(text.contains("isn't a valid TIFF image"), "{text}");
    }
}

#[test]
fn a_tiled_old_style_lzw_page_is_judged_by_its_tile_offsets() {
    let bytes = tiled(&[0, 1, 2, 3, 4, 5, 6, 7]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tiled.tif");
    std::fs::write(&path, &bytes).unwrap();
    for text in [
        decode_from_memory(&bytes).unwrap_err().to_string(),
        decode_from_path(&path).unwrap_err().to_string(),
    ] {
        assert!(
            text.contains("page 1 uses a TIFF variant Iqleb can't read (old-style LZW)"),
            "{text}"
        );
    }
}
