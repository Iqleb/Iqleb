#[path = "support/counting_allocator.rs"]
mod counting_allocator;
#[path = "support/gif_fixtures.rs"]
mod gif_fixtures;

use counting_allocator::{peak_above_baseline, Counting};
use iqleb_image::{decode_frame, MAX_DECODE_ALLOC_BYTES};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn a_one_pixel_frame_on_a_49_megapixel_canvas_decodes_within_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("canvas.gif");
    std::fs::write(&path, gif_fixtures::one_pixel_frame(7000, 7000)).unwrap();
    let (peak, image) = peak_above_baseline(|| decode_frame(&path, 0).unwrap());
    assert_eq!((image.width(), image.height()), (7000, 7000));
    assert!(
        peak as u64 <= MAX_DECODE_ALLOC_BYTES,
        "the decode peaked at {peak} bytes"
    );
}
