mod support {
    pub mod declared_tiff;
}

use iqleb_image::{decode_from_path, ImageError};
use support::declared_tiff::{declared_tiff, Declared};

fn tiled_planar(samples: u16) -> Declared {
    Declared {
        width: 16,
        height: 16,
        bits: 8,
        samples,
        rows_per_strip: 16,
        byte_count: 256,
        tiled: true,
        planar: Some(2),
        ..Declared::default()
    }
}

fn decode(samples: u16) -> Result<(u32, u32), ImageError> {
    let declared = tiled_planar(samples);
    let data = vec![7u8; declared.byte_count as usize];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("planar.tif");
    std::fs::write(&path, declared_tiff(&declared, &data)).unwrap();
    decode_from_path(&path).map(|image| (image.width(), image.height()))
}

#[test]
fn a_tiled_grey_page_declaring_separate_planes_converts_because_one_sample_has_one_plane() {
    assert_eq!(decode(1).unwrap(), (16, 16));
}

#[test]
fn a_tiled_page_of_two_or_more_samples_stored_as_separate_planes_is_refused_with_its_variant() {
    for samples in [2, 3] {
        let result = decode(samples);
        let Err(ImageError::UnsupportedTiffPage { variant, .. }) = result else {
            panic!("{samples} samples not refused as an unsupported variant: {result:?}");
        };
        assert_eq!(variant, "tiles stored as separate planes are unsupported");
    }
}
