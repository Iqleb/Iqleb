use iqleb_image::{decode_from_memory, decode_from_path, read_header_from_memory};

fn bmp(header: &[u8], tail: &[u8]) -> Vec<u8> {
    let mut bytes = b"BM".to_vec();
    bytes.extend((14 + header.len() as u32 + tail.len() as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend((14 + header.len() as u32).to_le_bytes());
    bytes.extend(header);
    bytes.extend(tail);
    bytes
}

fn info_header(size: u32, bits: u16, compression: u32) -> Vec<u8> {
    let mut header = size.to_le_bytes().to_vec();
    header.extend(2i32.to_le_bytes());
    header.extend(2i32.to_le_bytes());
    header.extend(1u16.to_le_bytes());
    header.extend(bits.to_le_bytes());
    header.extend(compression.to_le_bytes());
    header.resize(size as usize, 0);
    header
}

fn variants() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("OS/2 v2 header", bmp(&info_header(64, 8, 0), &[0; 1040])),
        (
            "OS/2 v2 header",
            bmp(&info_header(16, 8, 0)[..16], &[0; 1040]),
        ),
        ("64 bits per pixel", bmp(&info_header(40, 64, 0), &[0; 32])),
        ("JPEG compression", bmp(&info_header(40, 0, 4), &[0; 32])),
        ("PNG compression", bmp(&info_header(40, 0, 5), &[0; 32])),
        ("PNG compression", bmp(&info_header(124, 0, 5), &[0; 32])),
    ]
}

fn assert_variant(text: &str, variant: &str) {
    assert!(
        text.contains(&format!("is a BMP variant Iqleb can't read ({variant})")),
        "{text}"
    );
    assert!(!text.contains("isn't a valid"), "{text}");
}

#[test]
fn a_valid_variant_iqleb_cannot_read_is_named_not_called_invalid() {
    let dir = tempfile::tempdir().unwrap();
    for (variant, bytes) in variants() {
        let path = dir.path().join("variant.bmp");
        std::fs::write(&path, &bytes).unwrap();
        assert_variant(&decode_from_path(&path).unwrap_err().to_string(), variant);
        assert_variant(
            &decode_from_memory(&bytes).unwrap_err().to_string(),
            variant,
        );
        assert_variant(
            &read_header_from_memory(&bytes).unwrap_err().to_string(),
            variant,
        );
    }
}

#[test]
fn a_variant_header_cut_short_stays_invalid() {
    for (_, bytes) in variants() {
        let header_end = 14 + u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
        for cut in [18, 24, header_end - 1] {
            let text = decode_from_memory(&bytes[..cut]).unwrap_err().to_string();
            assert!(!text.contains("variant Iqleb can't read"), "{cut}: {text}");
        }
    }
}

#[test]
fn a_damaged_header_keeps_the_invalid_wording() {
    let dir = tempfile::tempdir().unwrap();
    for header in [
        info_header(41, 8, 0),
        info_header(40, 7, 0),
        info_header(40, 8, 9),
        info_header(40, 24, 2),
    ] {
        let path = dir.path().join("damaged.bmp");
        std::fs::write(&path, bmp(&header, &[0; 64])).unwrap();
        let text = decode_from_path(&path).unwrap_err().to_string();
        assert!(text.contains("isn't a valid BMP image"), "{text}");
    }
}

#[test]
fn a_header_with_a_plain_depth_and_compression_still_decodes() {
    let bytes = bmp(&info_header(40, 24, 0), &[7; 16]);
    assert_eq!(decode_from_memory(&bytes).unwrap().width(), 2);
}

#[test]
fn an_empty_variant_keeps_the_empty_axis_wording() {
    for (_, mut bytes) in variants() {
        bytes[18..22].copy_from_slice(&0i32.to_le_bytes());
        let text = decode_from_memory(&bytes).unwrap_err().to_string();
        if bytes[14] >= 40 {
            assert!(text.contains("width of 0"), "{text}");
        }
    }
}

#[test]
fn each_extended_header_size_is_a_boundary_of_the_variant_check() {
    for (size, compression, variant) in [
        (52u32, 5u32, "PNG compression"),
        (56, 4, "JPEG compression"),
        (108, 5, "PNG compression"),
        (124, 4, "JPEG compression"),
    ] {
        let bytes = bmp(&info_header(size, 0, compression), &[0; 64]);
        assert_variant(
            &decode_from_memory(&bytes).unwrap_err().to_string(),
            variant,
        );
        for neighbour in [size - 1, size + 1] {
            let bytes = bmp(&info_header(neighbour, 0, compression), &[0; 64]);
            let text = decode_from_memory(&bytes).unwrap_err().to_string();
            assert!(
                !text.contains("variant Iqleb can't read"),
                "{neighbour}: {text}"
            );
        }
    }
}
