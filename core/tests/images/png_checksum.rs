use crate::common::options::options_for;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use iqleb_core::{convert, inspect, OutputFormat};

fn png_with_flipped_crc(kind: &[u8; 4]) -> Vec<u8> {
    let pixels: Vec<u8> = (0..16 * 16 * 3).map(|i| (i * 7) as u8).collect();
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(&pixels, 16, 16, ExtendedColorType::Rgb8)
        .unwrap();
    let mut at = 8;
    loop {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        if &bytes[at + 4..at + 8] == kind {
            bytes[at + 8 + length] ^= 0xff;
            return bytes;
        }
        at += 12 + length;
    }
}

#[test]
fn a_bad_critical_chunk_checksum_is_refused_in_plain_words_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    for kind in [b"IHDR", b"IDAT"] {
        let name = std::str::from_utf8(kind).unwrap();
        let input = dir.path().join("damaged.png");
        std::fs::write(&input, png_with_flipped_crc(kind)).unwrap();
        let mut errors = vec![inspect(&input, None).unwrap_err()];
        for to in [OutputFormat::Bmp, OutputFormat::Jpeg, OutputFormat::Pdf] {
            let output = dir.path().join("out");
            let options = options_for(to);
            errors.push(convert(&input, &output, &options, |_| {}).unwrap_err());
            assert!(!output.exists());
        }
        for error in errors {
            assert_eq!(error.kind(), "invalid-data", "{error}");
            assert_eq!(
                error.to_string(),
                format!(
                    "'{}' isn't valid — expected PNG: the checksum (CRC) of the {name} chunk does not match its data; the file is damaged",
                    input.display()
                )
            );
            let fields = error.fields();
            assert!(
                fields.contains(&("detailTag", "image-chunk-checksum".to_string())),
                "{error}"
            );
            assert!(fields.contains(&("chunk", name.to_string())), "{error}");
        }
    }
}
