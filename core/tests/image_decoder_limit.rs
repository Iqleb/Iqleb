use crate::common::write_file;
use iqleb_core::inspect;

fn canvas_with_one_pixel_frame(side: u16) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend(side.to_le_bytes());
    out.extend(side.to_le_bytes());
    out.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    out.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
    out.extend([0x02, 0x02, 0x44, 0x01, 0x00, 0x3B]);
    out
}

#[test]
fn a_gif_the_decoder_limit_refuses_is_still_inspected_from_its_header() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "huge.gif", canvas_with_one_pixel_frame(12_000));
    let inspection = inspect(&path, None).unwrap();
    let image = inspection.image.unwrap();
    assert_eq!((image.width, image.height), (12_000, 12_000));
    assert_eq!(image.color_type, "RGBA8");
    assert_eq!(image.frames, 1);
}
