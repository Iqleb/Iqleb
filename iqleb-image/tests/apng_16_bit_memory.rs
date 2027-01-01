#[path = "support/zero_png.rs"]
#[allow(dead_code)]
mod zero_png;

use std::path::{Path, PathBuf};

use iqleb_image::{decode_frame, decode_frames, frame_count, read_header_from_path, ImageError};
use zero_png::{chunk, zero_zlib};

fn channels(colour_type: u8) -> u64 {
    match colour_type {
        0 => 1,
        4 => 2,
        2 => 3,
        _ => 4,
    }
}

fn apng(width: u32, height: u32, depth: u8, colour_type: u8, complete: bool) -> Vec<u8> {
    let row = 1 + u64::from(width) * channels(colour_type) * u64::from(depth) / 8;
    let data = if complete {
        zero_zlib(row * u64::from(height))
    } else {
        vec![0x78, 0x01]
    };
    let control = [
        0u32.to_be_bytes().as_slice(),
        &width.to_be_bytes(),
        &height.to_be_bytes(),
        &[0; 8],
        &1u16.to_be_bytes(),
        &10u16.to_be_bytes(),
        &[0, 0],
    ]
    .concat();
    [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(
            b"IHDR",
            &[
                width.to_be_bytes().as_slice(),
                &height.to_be_bytes(),
                &[depth, colour_type, 0, 0, 0],
            ]
            .concat(),
        ),
        chunk(b"acTL", &[1u32.to_be_bytes(), [0; 4]].concat()),
        chunk(b"fcTL", &control),
        chunk(b"IDAT", &data),
        chunk(b"IEND", &[]),
    ]
    .concat()
}

fn write(dir: &Path, bytes: &[u8]) -> PathBuf {
    let path = dir.join("canvas.png");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn assert_refused_alike(path: &Path, case: &str) {
    let counted = frame_count(path).unwrap_err();
    let decoded = decode_frame(path, 0).unwrap_err();
    let streamed = decode_frames(path, |_| true).unwrap_err();
    assert!(
        matches!(counted, ImageError::NeedsMemory { .. }),
        "{case}: {counted}"
    );
    assert_eq!(format!("{counted:?}"), format!("{decoded:?}"), "{case}");
    assert_eq!(format!("{counted:?}"), format!("{streamed:?}"), "{case}");
    if let Err(header) = read_header_from_path(path) {
        assert!(
            matches!(header, ImageError::NeedsMemory { .. }),
            "{case}: {header}"
        );
    }
}

fn passes_the_memory_check(path: &Path) -> bool {
    !matches!(decode_frame(path, 0), Err(ImageError::NeedsMemory { .. }))
}

const SIXTEEN_BYTES_PER_PIXEL: [u8; 3] = [0, 4, 6];

#[test]
fn a_16_bit_apng_past_the_ceiling_is_refused_by_convert_as_inspect_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (0, 8192, 4097),
        (4, 8192, 4097),
        (6, 8192, 4097),
        (6, 16_384, 4097),
        (2, 5462, 5461),
        (2, 16_384, 4097),
    ];
    for (colour_type, width, height) in cases {
        let path = write(dir.path(), &apng(width, height, 16, colour_type, true));
        assert_refused_alike(&path, &format!("ct{colour_type} {width}x{height}"));
    }
}

#[test]
fn a_16_bit_apng_past_the_ceiling_is_refused_before_its_data_is_read() {
    let dir = tempfile::tempdir().unwrap();
    for colour_type in [0, 2, 4, 6] {
        let path = write(dir.path(), &apng(8192, 4098, 16, colour_type, false));
        assert_refused_alike(&path, &format!("ct{colour_type}"));
    }
}

#[test]
fn a_16_bit_apng_at_the_ceiling_passes_the_memory_check() {
    let dir = tempfile::tempdir().unwrap();
    for colour_type in SIXTEEN_BYTES_PER_PIXEL {
        let path = write(dir.path(), &apng(8192, 4096, 16, colour_type, false));
        assert!(passes_the_memory_check(&path), "ct{colour_type}");
    }
    let path = write(dir.path(), &apng(5461, 5461, 16, 2, false));
    assert!(passes_the_memory_check(&path), "ct2");
}

#[test]
fn a_16_bit_apng_one_row_past_the_ceiling_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for colour_type in SIXTEEN_BYTES_PER_PIXEL {
        let path = write(dir.path(), &apng(8192, 4097, 16, colour_type, false));
        assert!(!passes_the_memory_check(&path), "ct{colour_type}");
    }
    let path = write(dir.path(), &apng(5462, 5461, 16, 2, false));
    assert!(!passes_the_memory_check(&path), "ct2");
}

#[test]
fn a_16_bit_apng_that_fits_still_decodes() {
    let dir = tempfile::tempdir().unwrap();
    for colour_type in [0, 2, 4, 6] {
        let path = write(dir.path(), &apng(3000, 3000, 16, colour_type, true));
        assert_eq!(frame_count(&path).unwrap(), 1, "ct{colour_type}");
        let image = decode_frame(&path, 0).unwrap();
        assert_eq!((image.width(), image.height()), (3000, 3000));
    }
}

#[test]
fn an_8_bit_apng_keeps_its_own_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let ceilings = [
        (0, (5619, 5619), (5620, 5620)),
        (2, (5315, 5315), (5316, 5316)),
        (4, (5461, 5461), (5462, 5462)),
        (6, (5181, 5181), (5182, 5182)),
    ];
    for (colour_type, fits, refused) in ceilings {
        let path = write(dir.path(), &apng(fits.0, fits.1, 8, colour_type, true));
        assert!(passes_the_memory_check(&path), "ct{colour_type} {fits:?}");
        let path = write(
            dir.path(),
            &apng(refused.0, refused.1, 8, colour_type, true),
        );
        assert!(
            !passes_the_memory_check(&path),
            "ct{colour_type} {refused:?}"
        );
    }
}
