use crate::common::options::options_for;
use iqleb_core::{convert, inspect, OutputFormat};

fn bmp_with(header_size: u32, bits: u16, compression: u32) -> Vec<u8> {
    let mut header = header_size.to_le_bytes().to_vec();
    header.extend(2i32.to_le_bytes());
    header.extend(2i32.to_le_bytes());
    header.extend(1u16.to_le_bytes());
    header.extend(bits.to_le_bytes());
    header.extend(compression.to_le_bytes());
    header.resize(header_size as usize, 0);
    let mut bytes = b"BM".to_vec();
    bytes.extend((14 + header_size + 32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend((14 + header_size).to_le_bytes());
    bytes.extend(header);
    bytes.extend([0; 32]);
    bytes
}

fn old_style_lzw_tiff() -> Vec<u8> {
    let mut bytes = b"II*\0".to_vec();
    bytes.extend(8u32.to_le_bytes());
    bytes.extend(9u16.to_le_bytes());
    for (tag, kind, value) in [
        (256u16, 3u16, 4u32),
        (257, 3, 4),
        (258, 3, 8),
        (259, 3, 5),
        (262, 3, 1),
        (273, 4, 122),
        (277, 3, 1),
        (278, 3, 4),
        (279, 4, 8),
    ] {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(kind.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend([0; 4]);
    bytes.extend([0, 1, 2, 3, 4, 5, 6, 7]);
    bytes
}

#[test]
fn an_unreadable_bmp_or_tiff_variant_is_a_read_failure_with_a_detail_tag() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (
            "a.bmp",
            bmp_with(64, 8, 0),
            "bmp-variant-unsupported",
            ("variant", "OS/2 v2 header"),
        ),
        (
            "b.bmp",
            bmp_with(40, 64, 0),
            "bmp-variant-unsupported",
            ("variant", "64 bits per pixel"),
        ),
        (
            "c.bmp",
            bmp_with(40, 0, 4),
            "bmp-variant-unsupported",
            ("variant", "JPEG compression"),
        ),
        (
            "d.bmp",
            bmp_with(40, 0, 5),
            "bmp-variant-unsupported",
            ("variant", "PNG compression"),
        ),
        (
            "e.tif",
            old_style_lzw_tiff(),
            "tiff-page-unsupported",
            ("innerMessage", "old-style LZW"),
        ),
    ];
    for (name, bytes, tag, (key, value)) in cases {
        let input = dir.path().join(name);
        std::fs::write(&input, bytes).unwrap();
        let output = dir.path().join("out.png");
        let options = options_for(OutputFormat::Png);
        for error in [
            inspect(&input, None).unwrap_err(),
            convert(&input, &output, &options, |_| {}).unwrap_err(),
        ] {
            let fields = error.fields();
            assert_eq!(error.kind(), "read-failed", "{name}: {error}");
            assert!(
                fields.contains(&("detailTag", tag.to_string())),
                "{name}: {error}"
            );
            assert!(
                fields.contains(&(key, value.to_string())),
                "{name}: {error}"
            );
            assert!(
                error
                    .to_string()
                    .contains(&format!("variant Iqleb can't read ({value})")),
                "{name}: {error}"
            );
            assert!(
                !error.to_string().contains("isn't valid"),
                "{name}: {error}"
            );
        }
        assert!(!output.exists(), "{name}");
    }
}
