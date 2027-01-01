#[path = "support/gif_fixtures.rs"]
mod gif_fixtures;

use std::path::PathBuf;

use gif_fixtures::{one_pixel_frame, solid_frame};
use iqleb_image::{decode_frame, read_header_from_path, ImageError};

fn write(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("canvas.gif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn agree(bytes: &[u8]) -> (Result<u32, ImageError>, Result<(), ImageError>) {
    let (_dir, path) = write(bytes);
    (
        read_header_from_path(&path).map(|header| header.width),
        decode_frame(&path, 0).map(|_| ()),
    )
}

#[test]
fn the_header_read_and_the_decoder_switch_from_accepting_to_refusing_at_the_same_canvas() {
    let probes = [
        (8191, one_pixel_frame(8191, 8191), true),
        (8192, one_pixel_frame(8192, 8192), false),
        (6688, solid_frame((6688, 6688), (6688, 6688)), true),
        (6689, solid_frame((6689, 6689), (6689, 6689)), false),
    ];
    for (side, bytes, fits) in probes {
        let (header, decode) = agree(&bytes);
        if fits {
            assert_eq!(header.unwrap(), side);
            decode.unwrap();
        } else {
            for refused in [header.map(|_| ()), decode] {
                assert!(
                    matches!(refused, Err(ImageError::NeedsMemory { .. })),
                    "{refused:?}"
                );
            }
        }
    }
}

#[test]
fn a_thin_frame_is_charged_for_its_area_not_its_width_or_height_squared() {
    for frame in [(8000, 2), (2, 8000)] {
        let (header, decode) = agree(&solid_frame((8000, 8000), frame));
        assert_eq!(header.unwrap(), 8000);
        assert!(decode.is_ok());
    }
}
