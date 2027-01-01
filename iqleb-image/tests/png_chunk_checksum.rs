use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use iqleb_image::{
    checksum_mismatch_chunk, decode_failure_text, decode_from_memory, read_header_from_memory,
    DecodedImage, ImageError,
};

fn png() -> Vec<u8> {
    let pixels: Vec<u8> = (0..16 * 16 * 3).map(|i| (i * 7) as u8).collect();
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&pixels, 16, 16, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn chunk_at(bytes: &[u8], kind: &[u8; 4]) -> usize {
    let mut at = 8;
    loop {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        if &bytes[at + 4..at + 8] == kind {
            return at;
        }
        at += 12 + length;
    }
}

fn with_crc_flipped(kind: &[u8; 4]) -> Vec<u8> {
    let mut bytes = png();
    let at = chunk_at(&bytes, kind);
    let length = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    bytes[at + 8 + length] ^= 0xff;
    bytes
}

fn sources(bytes: &[u8]) -> Vec<image::ImageError> {
    let sources: Vec<_> = [
        decode_from_memory(bytes).map(drop),
        read_header_from_memory(bytes).map(drop),
    ]
    .into_iter()
    .filter_map(Result::err)
    .map(|error| match error {
        ImageError::InvalidImage { source, .. } | ImageError::InvalidImageData { source, .. } => {
            source
        }
        other => panic!("{other}"),
    })
    .collect();
    assert!(!sources.is_empty());
    sources
}

fn refusals(bytes: &[u8]) -> Vec<String> {
    sources(bytes).iter().map(decode_failure_text).collect()
}

#[test]
fn a_bad_checksum_in_a_critical_chunk_names_the_chunk() {
    for kind in [b"IHDR", b"IDAT"] {
        let name = std::str::from_utf8(kind).unwrap();
        for source in sources(&with_crc_flipped(kind)) {
            assert_eq!(checksum_mismatch_chunk(&source).as_deref(), Some(name));
            assert_eq!(
                decode_failure_text(&source),
                format!("the checksum (CRC) of the {name} chunk does not match its data; the file is damaged")
            );
        }
    }
}

#[test]
fn a_damaged_chunk_header_names_the_chunk_instead_of_printing_a_rust_struct() {
    let mut renamed = png();
    let at = chunk_at(&renamed, b"IDAT");
    renamed[at + 7] = 0xab;
    let mut moved = png();
    moved[12] = 0;
    let texts: Vec<String> = [renamed, moved]
        .iter()
        .flat_map(|input| refusals(input))
        .collect();
    assert!(
        texts
            .iter()
            .any(|text| text.ends_with("Unrecognized critical chunk: IDA?")),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|text| text.ends_with("??HDR chunk appeared before IHDR chunk")),
        "{texts:?}"
    );
    for text in texts {
        assert!(!text.contains("ChunkType {"), "{text}");
        assert!(!text.contains("critical:"), "{text}");
    }
}

#[test]
fn a_bad_checksum_in_an_ancillary_chunk_still_converts() {
    let mut bytes = png();
    let at = chunk_at(&bytes, b"IDAT");
    let mut text = 4u32.to_be_bytes().to_vec();
    text.extend_from_slice(b"tEXtk\0vv");
    text.extend_from_slice(&[0; 4]);
    bytes.splice(at..at, text);
    let decoded: DecodedImage = decode_from_memory(&bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (16, 16));
}
