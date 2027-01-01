use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, image_thumbnail, inspect, OutputFormat};

fn bmp(width: i32, height: i32) -> Vec<u8> {
    let mut bytes = b"BM".to_vec();
    bytes.extend_from_slice(&58u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 24, 0]);
    bytes.extend_from_slice(&[0; 24]);
    bytes.extend_from_slice(&[10, 20, 30, 0]);
    bytes
}

#[test]
fn a_bmp_declaring_a_zero_axis_is_refused_with_its_size_and_no_decoder_wording() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("w0.bmp", bmp(0, 4), "it declares a width of 0 px (0×4)"),
        ("h0.bmp", bmp(4, 0), "it declares a height of 0 px (4×0)"),
        ("both0.bmp", bmp(0, 0), "it declares a width of 0 px (0×0)"),
        (
            "w0_down.bmp",
            bmp(0, -4),
            "it declares a width of 0 px (0×4)",
        ),
        (
            "h0_neg.bmp",
            bmp(-4, 0),
            "it declares a height of 0 px (4×0)",
        ),
    ];
    for (name, bytes, expected) in cases {
        let path = write_file(dir.path(), name, bytes);
        let message = format!(
            "'{}' isn't valid — expected BMP: {expected}",
            path.display()
        );
        let options = options_for(OutputFormat::Png);
        let converted = convert(&path, &path.with_extension("png"), &options, |_| {});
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

#[test]
fn a_top_down_bmp_with_a_negative_height_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "top_down.bmp", bmp(1, -1));
    let output = dir.path().join("top_down.png");
    let options = options_for(OutputFormat::Png);
    convert(&path, &output, &options, |_| {}).unwrap();
    assert!(output.metadata().unwrap().len() > 0);
}
