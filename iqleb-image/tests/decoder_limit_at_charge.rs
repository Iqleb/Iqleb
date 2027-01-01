mod support {
    pub mod flat_bmp;
    pub mod flat_jpeg;
    pub mod flat_webp;
    pub mod zero_png;
}

use std::path::Path;

use iqleb_image::{decode_from_path, ImageError, MAX_DECODE_ALLOC_BYTES};
use support::flat_bmp::write_flat_bmp;
use support::flat_jpeg::flat_jpeg;
use support::flat_webp::{flat_lossless, riff};
use support::zero_png::zero_png;

fn bmp_charge(side: u64) -> u64 {
    (side * side * 108).div_ceil(30)
}

#[test]
fn the_largest_square_under_the_limit_converts_and_one_pixel_larger_each_way_is_refused() {
    type Write = fn(&Path, u32);
    let png: Write = |path, side| std::fs::write(path, zero_png(side, side, 16, 6)).unwrap();
    let jpeg: Write = |path, side| std::fs::write(path, flat_jpeg(side, side)).unwrap();
    let webp: Write =
        |path, side| std::fs::write(path, riff(&flat_lossless(side, side, [0; 4]))).unwrap();
    let bmp: Write = |path, side| write_flat_bmp(path, side, side, 24);
    let dir = tempfile::tempdir().unwrap();
    for (name, write, side, charge, charge_above) in [
        ("edge.png", png, 6615, 536_767_560, 536_929_861),
        ("edge.jpg", jpeg, 11_732, 536_795_314, 536_886_828),
        ("edge.webp", webp, 10_160, 536_773_120, 536_878_790),
        (
            "edge.bmp",
            bmp,
            12_211,
            bmp_charge(12_211),
            bmp_charge(12_212),
        ),
    ] {
        let path = dir.path().join(name);
        write(&path, side);
        assert!(charge <= MAX_DECODE_ALLOC_BYTES);
        let error = decode_from_path(&path).err();
        assert!(error.is_none(), "{name}: {error:?}");
        write(&path, side + 1);
        assert!(charge_above > MAX_DECODE_ALLOC_BYTES);
        let error = decode_from_path(&path).err();
        assert!(
            matches!(error, Some(ImageError::NeedsMemory { .. })),
            "{name}: {error:?}"
        );
    }
}
