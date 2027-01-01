#[path = "support/tiff_fixtures.rs"]
#[allow(dead_code)]
mod tiff_fixtures;

use iqleb_image::{decode_from_memory, decode_from_path};
use tiff_fixtures::{build, Page};

fn pixels(samples: usize) -> Vec<u8> {
    (0..4 * 2 * samples).map(|i| (i * 11 + 5) as u8).collect()
}

fn tiff(samples: u16, bits: &[u16], photometric: u16) -> Vec<u8> {
    let page = Page::new(
        4,
        2,
        pixels(usize::from(samples)),
        &[(258, bits), (262, &[photometric]), (277, &[samples])],
    );
    build(&[page]).0
}

fn path_of(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bits.tif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn extra_bits_per_sample_values_are_ignored_like_libtiff() {
    for (samples, extra, photometric) in [
        (3, &[8, 8, 8, 1][..], 2),
        (3, &[8, 8, 8, 8, 8][..], 2),
        (1, &[8, 8][..], 1),
        (1, &[8, 8, 8][..], 1),
    ] {
        let exact = tiff(samples, &vec![8; usize::from(samples)], photometric);
        let spare = tiff(samples, extra, photometric);
        let (_dir, path) = path_of(&spare);
        let (_exact_dir, exact_path) = path_of(&exact);
        for (found, expected) in [
            (decode_from_path(&path), decode_from_path(&exact_path)),
            (decode_from_memory(&spare), decode_from_memory(&exact)),
        ] {
            assert_eq!(
                found.unwrap().to_rgba8(),
                expected.unwrap().to_rgba8(),
                "{samples} samples with {extra:?}"
            );
        }
    }
}
