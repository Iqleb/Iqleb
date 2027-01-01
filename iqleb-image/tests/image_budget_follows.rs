mod support {
    pub mod declared_tiff;
    pub mod gif_fixtures;
    pub mod limit_message;
}

use std::path::PathBuf;

use iqleb_image::{
    decode_frame, decode_from_path, frame_decode_concurrency, inspect_summary,
    set_memory_budget_source, ColorType, ImageError, ImageMemoryDetail,
};
use support::declared_tiff::{declared_tiff, Declared};
use support::gif_fixtures::solid_frame;
use support::limit_message::limit_message;

const SIX_GIB: u64 = 6 * 1024 * 1024 * 1024;

fn follow_the_budget() {
    set_memory_budget_source(|| SIX_GIB);
}

fn write(name: &str, bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn covering_frame(width: u16, height: u16) -> Vec<u8> {
    solid_frame((width, height), (width, height))
}

#[test]
fn an_8000_by_6000_gif_converts_under_a_large_budget() {
    follow_the_budget();
    let (_dir, path) = write("big.gif", &covering_frame(8000, 6000));
    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (8000, 6000));
    assert_eq!(image.color_type(), ColorType::Rgba8);
}

#[test]
fn a_gif_canvas_past_the_cap_says_no_setting_raises_it() {
    follow_the_budget();
    let (_dir, path) = write("huge.gif", &covering_frame(10_000, 10_000));
    let (max_alloc, message) = limit_message(decode_from_path(&path).unwrap_err());
    assert_eq!(max_alloc, "1.0 GiB");
    assert_eq!(
        message,
        "decoding it needs 1144.4 MiB of working memory, above the 1024.0 MiB limit; \
         no setting raises it above 1.0 GiB, so only a smaller image fits"
    );
}

#[test]
fn a_strip_declared_far_larger_than_the_file_is_refused_by_its_declared_size() {
    follow_the_budget();
    let declared = Declared {
        width: 8000,
        height: 8000,
        bits: 8,
        samples: 3,
        rows_per_strip: 8000,
        byte_count: 4_000_000_000,
        ..Declared::default()
    };
    let (_dir, path) = write("lying.tif", &declared_tiff(&declared, &[0; 64]));
    let (max_alloc, message) = limit_message(decode_from_path(&path).unwrap_err());
    assert_eq!(max_alloc, "1.0 GiB");
    assert_eq!(
        message,
        "decoding this page needs 3997.8 MiB of working memory, above the 1024.0 MiB limit; \
         no setting raises it above 1.0 GiB, but re-saving it in strips of a few rows would fit"
    );
}

#[test]
fn a_header_declaring_32768_by_32768_is_refused_by_the_header_estimate() {
    follow_the_budget();
    let declared = Declared {
        width: 32_768,
        height: 32_768,
        bits: 8,
        samples: 1,
        rows_per_strip: 32_768,
        byte_count: 16,
        ..Declared::default()
    };
    let (_dir, path) = write("huge.tif", &declared_tiff(&declared, &[0; 16]));
    assert!(matches!(
        decode_from_path(&path),
        Err(ImageError::NeedsMemory {
            detail: ImageMemoryDetail::HeaderTooBig { .. },
            ..
        })
    ));
    assert!(inspect_summary(&path, None).is_err());
}

#[test]
fn many_strips_each_declared_huge_are_refused_by_the_largest_one() {
    follow_the_budget();
    let declared = Declared {
        width: 4000,
        height: 4000,
        bits: 8,
        samples: 3,
        rows_per_strip: 1,
        byte_count: 4_000_000_000,
        ..Declared::default()
    };
    let (_dir, path) = write("strips.tif", &declared_tiff(&declared, &[0; 64]));
    let (max_alloc, message) = limit_message(decode_from_path(&path).unwrap_err());
    assert_eq!(max_alloc, "1.0 GiB");
    assert_eq!(
        message,
        "decoding this page needs 3860.5 MiB of working memory, above the 1024.0 MiB limit; \
         no setting raises it above 1.0 GiB, but re-saving it in strips of a few rows would fit"
    );
}

#[test]
fn a_frame_fan_out_is_bounded_by_the_budget_over_the_frame_size() {
    follow_the_budget();
    let (_gif_dir, gif) = write("big.gif", &covering_frame(8000, 6000));
    assert_eq!(frame_decode_concurrency(&gif), 5);
    let declared = Declared {
        width: 4000,
        height: 3000,
        bits: 8,
        samples: 3,
        rows_per_strip: 3000,
        byte_count: 16,
        ..Declared::default()
    };
    let (_tiff_dir, tiff) = write("page.tif", &declared_tiff(&declared, &[0; 16]));
    assert_eq!(frame_decode_concurrency(&tiff), 22);
    let (_small_dir, small) = write("small.gif", &covering_frame(10, 10));
    assert!(frame_decode_concurrency(&small) > 1_000_000);
}

#[test]
fn the_frame_stream_of_a_gif_follows_the_budget_too() {
    follow_the_budget();
    let (_dir, path) = write("big.gif", &covering_frame(8000, 6000));
    let frame = decode_frame(&path, 0).unwrap();
    assert_eq!((frame.width(), frame.height()), (8000, 6000));
}

#[test]
fn a_direct_layout_tiff_between_the_floor_and_the_cap_reaches_its_data() {
    follow_the_budget();
    let declared = Declared {
        width: 11_000,
        height: 11_000,
        bits: 8,
        samples: 5,
        rows_per_strip: 11_000,
        byte_count: 16,
        tags: vec![(338, vec![0, 0])],
        ..Declared::default()
    };
    let (_dir, path) = write("direct.tif", &declared_tiff(&declared, &[0; 16]));
    assert!(matches!(
        decode_from_path(&path),
        Err(ImageError::InvalidImage { .. })
    ));
}
