use iqleb_image::{decode_failure_text, decode_from_memory, decode_from_path, ImageError};

const WIDTH: u32 = 4;
const HEIGHT: u32 = 2;

fn bmp(bits: u16, colours_used: u32, palette: usize, gap: usize, offset: Option<u32>) -> Vec<u8> {
    let stride = (WIDTH as usize * usize::from(bits)).div_ceil(32) * 4;
    let pixels: Vec<u8> = (0..stride * HEIGHT as usize)
        .map(|i| (i % palette.clamp(1, 255)) as u8)
        .collect();
    let mut header = 40u32.to_le_bytes().to_vec();
    header.extend((WIDTH as i32).to_le_bytes());
    header.extend((HEIGHT as i32).to_le_bytes());
    header.extend(1u16.to_le_bytes());
    header.extend(bits.to_le_bytes());
    header.extend([0; 4]);
    header.extend((pixels.len() as u32).to_le_bytes());
    header.extend([0; 8]);
    header.extend(colours_used.to_le_bytes());
    header.extend([0; 4]);
    let table: Vec<u8> = (0..palette)
        .flat_map(|i| [(i * 3) as u8, (i * 5) as u8, (i * 7) as u8, 0])
        .collect();
    let data_at = 14 + header.len() + table.len() + gap;
    let mut bytes = b"BM".to_vec();
    bytes.extend(((data_at + pixels.len()) as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(offset.unwrap_or(data_at as u32).to_le_bytes());
    bytes.extend(header);
    bytes.extend(table);
    bytes.extend(vec![0xAA; gap]);
    bytes.extend(pixels);
    bytes
}

fn text(error: &ImageError) -> String {
    match error {
        ImageError::InvalidImage { source, .. } | ImageError::InvalidImageData { source, .. } => {
            decode_failure_text(source)
        }
        other => other.to_string(),
    }
}

fn assert_refused(bytes: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("offset.bmp");
    std::fs::write(&path, bytes).unwrap();
    for error in [
        decode_from_path(&path).unwrap_err(),
        decode_from_memory(bytes).unwrap_err(),
    ] {
        let text = text(&error);
        assert!(text.contains("pixel data starts at byte"), "{text}");
    }
}

#[test]
fn an_offset_inside_the_declared_colour_table_is_refused() {
    assert_refused(&bmp(8, 16, 16, 0, Some(14 + 40)));
    assert_refused(&bmp(8, 16, 16, 0, Some(14 + 40 + 8)));
    assert_refused(&bmp(4, 16, 16, 0, Some(14 + 40 + 63)));
}

#[test]
fn an_offset_inside_the_headers_is_refused() {
    assert_refused(&bmp(24, 0, 0, 0, Some(0)));
    assert_refused(&bmp(24, 0, 0, 0, Some(14 + 39)));
    assert_refused(&bmp(8, 0, 256, 0, Some(10)));
}

#[test]
fn offsets_at_or_after_the_colour_table_still_convert() {
    for (bits, used, palette, gap) in [
        (8, 16, 16, 0),
        (8, 16, 16, 7),
        (4, 0, 16, 300),
        (24, 0, 0, 5),
    ] {
        let image = decode_from_memory(&bmp(bits, used, palette, gap, None)).unwrap();
        assert_eq!((image.width(), image.height()), (WIDTH, HEIGHT));
    }
}

fn headed(size: u32, offset: u32, tail: usize) -> Vec<u8> {
    let mut header = size.to_le_bytes().to_vec();
    if size == 12 {
        header.extend([4, 0, 2, 0, 1, 0, 24, 0]);
    } else {
        header.extend(4i32.to_le_bytes());
        header.extend(2i32.to_le_bytes());
        header.extend([1, 0, 24, 0]);
        header.resize(size as usize, 0);
    }
    let mut bytes = b"BM".to_vec();
    bytes.extend([0; 4]);
    bytes.extend([0; 4]);
    bytes.extend(offset.to_le_bytes());
    bytes.extend(header);
    bytes.extend(vec![0; tail]);
    bytes
}

#[test]
fn every_header_size_refuses_an_offset_inside_it() {
    for size in [12, 40, 52, 56, 108, 124] {
        for tail in [0, 64] {
            assert_refused(&headed(size, 14 + size - 1, tail));
        }
    }
}

#[test]
fn every_header_size_accepts_the_offset_that_ends_it() {
    for size in [12, 40, 52, 56, 108, 124] {
        let error = decode_from_memory(&headed(size, 14 + size, 32)).map(|_| ());
        let text = error.err().map(|error| text(&error)).unwrap_or_default();
        assert!(
            !text.contains("pixel data starts at byte"),
            "{size}: {text}"
        );
    }
}
