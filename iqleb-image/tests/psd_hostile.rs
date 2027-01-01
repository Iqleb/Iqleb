#[path = "support/psd_builder.rs"]
#[allow(dead_code)]
mod psd_builder;

use iqleb_image::{decode_frame, decode_from_path, read_header_from_path, ImageError};
use psd_builder::{length, packbits_literal, resource, rle, version_info, write, zlib, Psd};

fn refusal(psd: &Psd) -> ImageError {
    refusal_of(&psd.bytes())
}

fn refusal_of(bytes: &[u8]) -> ImageError {
    let dir = tempfile::tempdir().unwrap();
    decode_from_path(&write(&dir, "x.psd", bytes)).unwrap_err()
}

fn invalid_bytes(bytes: &[u8]) -> String {
    match refusal_of(bytes) {
        ImageError::InvalidPsd { reason, .. } => reason,
        other => panic!("expected InvalidPsd, got {other:?}"),
    }
}

fn invalid(psd: &Psd) -> String {
    invalid_bytes(&psd.bytes())
}

fn unsupported_bytes(bytes: &[u8]) -> String {
    match refusal_of(bytes) {
        ImageError::UnsupportedPsd { reason, .. } => reason,
        other => panic!("expected UnsupportedPsd, got {other:?}"),
    }
}

fn unsupported(psd: &Psd) -> String {
    unsupported_bytes(&psd.bytes())
}

fn pixel() -> Psd {
    Psd::rgb(1, 1, &[1, 2, 3])
}

#[test]
fn a_file_without_a_composite_is_refused_by_name() {
    let flagged = Psd {
        resources: version_info(false),
        ..pixel()
    };
    let reason = unsupported(&flagged);
    assert!(reason.contains("no flattened composite"), "{reason}");
    assert!(reason.contains("Maximize Compatibility"), "{reason}");
    let dir = tempfile::tempdir().unwrap();
    let path = flagged.write(&dir, "layered.psd");
    let message = read_header_from_path(&path).unwrap_err().to_string();
    assert!(message.starts_with("'"), "{message}");
    assert!(message.contains("layered.psd' can't be read as a Photoshop image"));
    let mut cut = pixel().bytes();
    cut.truncate(cut.len() - 5);
    assert!(unsupported_bytes(&cut).contains("no flattened composite"));
    let real = Psd {
        resources: version_info(true),
        ..pixel()
    };
    assert!(decode_from_path(&real.write(&dir, "real.psd")).is_ok());
}

#[test]
fn colour_modes_and_depths_without_a_conversion_are_refused_by_name() {
    for (mode, name) in [(7, "multichannel"), (8, "duotone"), (9, "Lab")] {
        let reason = unsupported(&Psd { mode, ..pixel() });
        assert!(
            reason.contains(name) && reason.contains("RGB mode"),
            "{reason}"
        );
    }
    assert!(unsupported(&Psd {
        mode: 0,
        depth: 1,
        channels: 1,
        ..pixel()
    })
    .contains("bitmap"));
    assert!(unsupported(&Psd {
        depth: 32,
        ..pixel()
    })
    .contains("32-bit floating-point"));
    assert!(invalid(&Psd {
        mode: 2,
        depth: 16,
        channels: 1,
        colour_data: vec![0; 768],
        ..Psd::rgb(1, 1, &[0, 0])
    })
    .contains("deeper than 8 bits"));
    assert!(invalid(&Psd {
        depth: 7,
        ..pixel()
    })
    .contains("bit depth 7"));
    assert!(invalid(&Psd { mode: 5, ..pixel() }).contains("colour mode 5"));
    assert!(invalid(&Psd {
        channels: 2,
        ..pixel()
    })
    .contains("fewer than"));
    assert!(invalid(&Psd {
        channels: 0,
        ..pixel()
    })
    .contains("0 channels"));
    assert!(invalid(&Psd {
        channels: 57,
        ..pixel()
    })
    .contains("57 channels"));
    assert!(invalid(&Psd {
        mode: 2,
        channels: 1,
        ..Psd::rgb(1, 1, &[0])
    })
    .contains("palette"));
    assert!(unsupported(&Psd {
        compression: 7,
        ..pixel()
    })
    .contains("compression 7"));
}

#[test]
fn a_damaged_header_is_refused() {
    let mut bytes = pixel().bytes();
    bytes[4..6].copy_from_slice(&3u16.to_be_bytes());
    assert!(invalid_bytes(&bytes).contains("version is 3"));
    bytes[..4].copy_from_slice(b"8BPX");
    assert!(invalid_bytes(&bytes).contains("8BPS"));
    assert_eq!(invalid_bytes(&bytes[..10]), "it ends early");
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0";
    assert!(matches!(
        refusal_of(png),
        ImageError::WrongExtension {
            expected: "PSD",
            actual: "PNG",
            ..
        }
    ));
}

#[test]
fn declared_dimensions_are_checked_before_any_allocation() {
    assert!(matches!(
        refusal(&Psd {
            width: 30_000,
            height: 30_000,
            depth: 16,
            ..pixel()
        }),
        ImageError::NeedsMemory { .. }
    ));
    assert!(matches!(
        refusal(&Psd {
            width: 40_000,
            ..pixel()
        }),
        ImageError::AxisTooLarge { .. }
    ));
    assert!(matches!(
        refusal(&Psd {
            width: 0,
            ..pixel()
        }),
        ImageError::EmptyAxis { format: "PSD", .. }
    ));
}

#[test]
fn section_lengths_past_their_container_are_refused() {
    let mut bytes = pixel().bytes();
    bytes[26..30].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(invalid_bytes(&bytes).contains("colour mode data"));
    let mut bytes = pixel().bytes();
    bytes[30..34].copy_from_slice(&0x7fff_0000u32.to_be_bytes());
    assert!(invalid_bytes(&bytes).contains("image resource section"));
    let mut oversized = resource(1039, &[0; 8]);
    oversized[8..12].copy_from_slice(&1_000u32.to_be_bytes());
    assert!(invalid(&Psd {
        resources: oversized,
        ..pixel()
    })
    .contains("image resource runs"));
    let psb = Psd {
        large: true,
        ..pixel()
    };
    let mut bytes = psb.bytes();
    bytes[34..42].copy_from_slice(&u64::MAX.to_be_bytes());
    assert!(invalid_bytes(&bytes).contains("layer and mask section"));
    let mut layers = length(false, 1_000);
    layers.extend_from_slice(&[0; 4]);
    assert!(invalid(&Psd { layers, ..pixel() }).contains("layer information runs"));
    let mut tagged = length(false, 0);
    tagged.extend_from_slice(&0u32.to_be_bytes());
    tagged.extend_from_slice(b"8BIMLr16");
    tagged.extend_from_slice(&u32::MAX.to_be_bytes());
    assert!(invalid(&Psd {
        layers: tagged,
        ..pixel()
    })
    .contains("layer information block"));
}

#[test]
fn many_resources_and_unknown_blocks_are_skipped_within_the_section() {
    let resources: Vec<u8> = (0..20_000u16)
        .flat_map(|id| resource(2000 + id % 900, &[0; 3]))
        .chain(b"MeSa\0\0\0\0\0\0\0\0\0\0".iter().copied())
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = Psd {
        resources,
        ..pixel()
    }
    .write(&dir, "x.psd");
    assert_eq!(
        decode_from_path(&path).unwrap().to_rgba8().2,
        [1, 2, 3, 255]
    );
}

#[test]
fn damaged_image_data_is_refused() {
    let mut cut = Psd::rgb(2, 2, &[0; 12]).bytes();
    cut.truncate(cut.len() - 1);
    assert!(invalid_bytes(&cut).contains("ends early"));
    let rows: Vec<Vec<u8>> = (0..3).map(|_| packbits_literal(&[1, 2, 3])).collect();
    let wide_rows = Psd {
        compression: 1,
        data: rle(false, &rows),
        ..Psd::rgb(2, 1, &[])
    };
    assert!(invalid(&wide_rows).contains("does not decode to the image width"));
    let mut huge_count = rle(false, &[vec![0, 1], vec![0, 2], vec![0, 3]]);
    huge_count[..2].copy_from_slice(&u16::MAX.to_be_bytes());
    assert!(invalid(&Psd {
        compression: 1,
        data: huge_count,
        ..pixel()
    })
    .contains("compressed row runs past"));
    assert!(invalid(&Psd {
        compression: 1,
        data: vec![0, 1],
        ..Psd::rgb(1, 50, &[])
    })
    .contains("row length table"));
    let repeat = Psd {
        compression: 1,
        data: rle(false, &[vec![0xff, 9], vec![0x80, 0xff, 8], vec![0xfe, 7]]),
        ..Psd::rgb(2, 1, &[])
    };
    assert!(invalid(&repeat).contains("image width"));
    let short_zip = Psd {
        compression: 2,
        data: zlib(&[1, 2]),
        ..pixel()
    };
    assert!(invalid(&short_zip).contains("ZIP"));
    assert!(invalid(&Psd {
        compression: 3,
        data: vec![0x78, 0x9c, 0xff, 0xff],
        ..pixel()
    })
    .contains("ZIP"));
}

#[test]
fn a_photoshop_file_has_one_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = pixel().write(&dir, "x.psd");
    assert!(decode_frame(&path, 0).is_ok());
    assert!(!read_header_from_path(&path).unwrap().reoriented);
    assert_eq!(iqleb_image::frame_count(&path).unwrap(), 1);
    assert!(matches!(
        decode_frame(&path, 1),
        Err(ImageError::FrameOutOfRange { count: 1, .. })
    ));
}
