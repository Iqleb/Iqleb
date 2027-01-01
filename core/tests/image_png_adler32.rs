use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};

use crate::images::{animation_fixtures::zlib_stored, png_chunk};

const BAD_ADLER_PNG: [u8; 67] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x37, 0x6e, 0xf9,
    0x24, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x08, 0xd7, 0x63, 0x60, 0x00, 0x00, 0xab,
    0xad, 0xad, 0x32, 0x0e, 0x16, 0x9b, 0xd8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

fn stored_with_bad_adler(raw: &[u8]) -> Vec<u8> {
    let mut stream = zlib_stored(raw);
    *stream.last_mut().unwrap() ^= 0xff;
    stream
}

fn bad_fdat_apng() -> Vec<u8> {
    let mut ihdr = 2u32.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&2u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let fctl = |seq: u32| {
        [
            seq.to_be_bytes().as_slice(),
            &2u32.to_be_bytes(),
            &2u32.to_be_bytes(),
            &0u32.to_be_bytes(),
            &0u32.to_be_bytes(),
            &1u16.to_be_bytes(),
            &10u16.to_be_bytes(),
            &[0, 0],
        ]
        .concat()
    };
    let raw = [
        0u8, 255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 0, 0, 255, 0, 255, 0,
    ];
    let idat = zlib_stored(&raw);
    let fdat_stream = stored_with_bad_adler(&raw);
    let fdat = [2u32.to_be_bytes().as_slice(), &fdat_stream].concat();
    [
        b"\x89PNG\r\n\x1a\n".as_slice(),
        &png_chunk(b"IHDR", &ihdr),
        &png_chunk(b"acTL", &[2u32.to_be_bytes(), 0u32.to_be_bytes()].concat()),
        &png_chunk(b"fcTL", &fctl(0)),
        &png_chunk(b"IDAT", &idat),
        &png_chunk(b"fcTL", &fctl(1)),
        &png_chunk(b"fdAT", &fdat),
        &png_chunk(b"IEND", &[]),
    ]
    .concat()
}

fn assert_image_damaged_refusal(error: &IqlebError) {
    let text = error.to_string();
    assert_eq!(error.kind(), "invalid-data", "{text}");
    assert!(
        text.ends_with("expected PNG: the PNG data is damaged"),
        "{text}"
    );
    let fields = error.fields();
    assert!(
        fields.contains(&("detailTag", "image-damaged".to_string())),
        "{fields:?}"
    );
    assert!(!fields.iter().any(|(_, v)| v == "foreign"), "{fields:?}");
    assert!(!text.contains("WrongChecksum"), "{text}");
    assert!(!text.contains("Corrupt deflate"), "{text}");
    assert!(!text.contains("ChunkType"), "{text}");
}

#[test]
fn png_adler32_mismatch_maps_to_invalid_data_image_damaged_in_our_words() {
    let dir = tempfile::tempdir().unwrap();
    let still = dir.path().join("bad-adler.png");
    std::fs::write(&still, BAD_ADLER_PNG).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Bmp,
        ..Default::default()
    };
    let err = convert(&still, &dir.path().join("out.bmp"), &options, |_| {}).unwrap_err();
    assert_image_damaged_refusal(&err);

    let apng = dir.path().join("bad-fdat.png");
    std::fs::write(&apng, bad_fdat_apng()).unwrap();
    let err = inspect(&apng, None).unwrap_err();
    assert_image_damaged_refusal(&err);
}

fn pdf_with_bad_adler_flate_streams() -> Vec<u8> {
    let content_raw =
        b"BT /F1 12 Tf 72 720 Td (Adler32 exempt) Tj ET q 2 0 0 2 72 600 cm /Im1 Do Q";
    let content_flate = stored_with_bad_adler(content_raw);
    let image_raw = [
        0xffu8, 0x00, 0x80, 0x00, 0xff, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff,
    ];
    let image_flate = stored_with_bad_adler(&image_raw);
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> /XObject << /Im1 6 0 R >> >> /Contents 4 0 R >>".to_vec(),
        [
            format!(
                "<< /Filter /FlateDecode /Length {} >>\nstream\n",
                content_flate.len()
            )
            .as_bytes(),
            &content_flate,
            b"\nendstream",
        ]
        .concat(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        [
            format!(
                "<< /Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                image_flate.len()
            )
            .as_bytes(),
            &image_flate,
            b"\nendstream",
        ]
        .concat(),
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    for (index, object) in objects.iter().enumerate() {
        pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        pdf.extend_from_slice(object);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    pdf.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    pdf
}

#[test]
fn pdf_flate_decode_stream_with_wrong_adler32_converts_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("bad-adler-flate.pdf");
    std::fs::write(&pdf_path, pdf_with_bad_adler_flate_streams()).unwrap();
    inspect(&pdf_path, None).unwrap();
    let txt_path = dir.path().join("out.txt");
    let options = ConvertOptions {
        to: OutputFormat::PlainText,
        ..Default::default()
    };
    convert(&pdf_path, &txt_path, &options, |_| {}).unwrap();
    let text = std::fs::read_to_string(&txt_path).unwrap();
    assert!(text.contains("Adler32 exempt"), "{text}");
}
