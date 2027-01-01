use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, image_thumbnail, inspect, OutputFormat};

fn bmp(width: i32, height: i32) -> Vec<u8> {
    let mut bytes = b"BM".to_vec();
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 24, 0]);
    bytes.extend_from_slice(&[0; 24]);
    bytes
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = width.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&ihdr);
    bytes.extend_from_slice(&[0; 4]);
    bytes
}

#[test]
fn a_declared_axis_past_the_cap_gets_the_documented_message_whatever_the_header() {
    let dir = tempfile::tempdir().unwrap();
    let max = i32::MAX as u32;
    let cases = [
        ("up_wide.bmp", bmp(70_000, 1), "70,000 px wide"),
        ("up_tall.bmp", bmp(1, 70_000), "70,000 px tall"),
        ("up_edge_wide.bmp", bmp(65_536, 1), "65,536 px wide"),
        ("up_edge_tall.bmp", bmp(1, 65_536), "65,536 px tall"),
        ("up_mid.bmp", bmp(40_000, 1), "40,000 px wide"),
        ("up_both.bmp", bmp(70_000, 70_000), "70,000 px wide"),
        ("down_wide.bmp", bmp(70_000, -1), "70,000 px wide"),
        ("down_tall.bmp", bmp(1, -70_000), "70,000 px tall"),
        ("max_both.png", png(max, max), "2,147,483,647 px wide"),
        ("max_wide.png", png(max, 1), "2,147,483,647 px wide"),
        ("max_tall.png", png(1, max), "2,147,483,647 px tall"),
        ("mid_wide.png", png(40_000, 40_000), "40,000 px wide"),
    ];
    for (name, bytes, expected) in cases {
        let path = write_file(dir.path(), name, bytes);
        let message = format!(
            "'{}' is {expected}; Iqleb reads images at most 32,768 px wide and tall",
            path.display()
        );
        let options = options_for(OutputFormat::Jpeg);
        let converted = convert(&path, &path.with_extension("jpg"), &options, |_| {});
        assert_eq!(converted.unwrap_err().to_string(), message, "{name}");
        assert_eq!(
            inspect(&path, None).unwrap_err().to_string(),
            message,
            "{name}"
        );
        assert_eq!(
            image_thumbnail(&path).unwrap_err().to_string(),
            message,
            "{name}"
        );
    }
}
