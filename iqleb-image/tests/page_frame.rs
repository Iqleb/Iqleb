#[path = "support/raw_builder.rs"]
#[allow(dead_code)]
mod raw_builder;
#[path = "support/zero_png.rs"]
#[allow(dead_code)]
mod zero_png;

use iqleb_image::{
    decode_from_path, frame_count_from_headers, page_frame, read_header_from_path, ImageError,
};
use raw_builder::{jpeg, write, Raw};
use zero_png::{chunk, zero_apng, zero_png};

const FINER_CHROMA: &[u8] = include_bytes!("support/finer_chroma.jpg");

#[test]
fn a_jpeg_layout_the_decoder_refuses_still_has_a_page_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "finer.jpg", FINER_CHROMA);
    assert!(matches!(
        decode_from_path(&path),
        Err(ImageError::UnsupportedJpegVariant { .. })
    ));
    let header = read_header_from_path(&path).unwrap();
    let frame = page_frame(&path, 0).unwrap();
    assert_eq!((frame.width, frame.height), (header.width, header.height));
}

#[test]
fn a_picture_too_large_to_decode_still_has_a_page_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "wide.png", &zero_png(6700, 6700, 16, 6));
    assert!(matches!(
        read_header_from_path(&path),
        Err(ImageError::NeedsMemory { .. })
    ));
    let frame = page_frame(&path, 0).unwrap();
    assert_eq!((frame.width, frame.height), (6700, 6700));
}

#[test]
fn a_raw_file_is_framed_by_its_preview_turned_as_the_container_says() {
    let dir = tempfile::tempdir().unwrap();
    for (orientation, size) in [(None, (64, 48)), (Some(1), (64, 48)), (Some(6), (48, 64))] {
        let raw = Raw {
            orientation,
            sensor: Some((64, 48)),
            ..Raw::new(vec![jpeg(64, 48, 3)])
        };
        let path = write(&dir, "photo.nef", &raw.bytes());
        let frame = page_frame(&path, 0).unwrap();
        assert_eq!((frame.width, frame.height), size, "{orientation:?}");
        assert_eq!(frame.resolution, None);
        assert_eq!(frame_count_from_headers(&path).unwrap(), 1);
    }
}

#[test]
fn a_png_is_counted_from_its_animation_control_after_its_header_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let still = write(&dir, "still.png", &zero_png(4, 4, 8, 6));
    assert_eq!(frame_count_from_headers(&still).unwrap(), 1);
    let moving = zero_apng(4, 4, 3);
    let whole = write(&dir, "moving.png", &moving);
    assert_eq!(frame_count_from_headers(&whole).unwrap(), 3);
    let data = moving.windows(4).position(|w| w == b"IDAT").unwrap();
    let cut = write(&dir, "cut.png", &moving[..data + 6]);
    assert_eq!(frame_count_from_headers(&cut).unwrap(), 3);
    assert!(iqleb_image::frame_count(&cut).is_err());
    let plain = zero_png(4, 4, 8, 6);
    let unused = [&plain[..33], &chunk(b"acTL", &[0; 8]), &plain[33..]].concat();
    let none = write(&dir, "none.png", &unused);
    assert_eq!(iqleb_image::frame_count(&none).unwrap(), 1);
    assert_eq!(frame_count_from_headers(&none).unwrap(), 1);
    let flat = write(&dir, "flat.png", &zero_png(0, 4, 8, 6));
    assert!(frame_count_from_headers(&flat).is_err());
}
