use std::path::{Path, PathBuf};

use iqleb_image::{
    decode_frame, decode_frames, decode_from_path, encode_to_memory, frame_count,
    read_header_from_path, DecodedImage, EncodeFormat, ImageError, ImageOptions,
};

const PALETTE: [u8; 12] = [255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0];

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

const INTERLACED_4X16: &str = "47494638396104001000f000008b3c8682c28421f904000000000021ff0b496d6167654d616769636b0e67616d6d613d302e343534353435002c00000000040010004002100c1e8690cd98d63bac1955a1ab31b202003b";

struct Piece {
    left: u16,
    top: u16,
    width: u16,
    height: u16,
    interlaced: bool,
    indices: Vec<u8>,
}

fn piece(left: u16, top: u16, width: u16, height: u16, colour: u8) -> Piece {
    Piece {
        left,
        top,
        width,
        height,
        interlaced: false,
        indices: vec![colour; usize::from(width) * usize::from(height)],
    }
}

fn gif_bytes(screen: (u16, u16), pieces: Vec<Piece>) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, screen.0, screen.1, &PALETTE).unwrap();
        for piece in pieces {
            let mut frame =
                gif::Frame::from_indexed_pixels(piece.width, piece.height, piece.indices, None);
            frame.left = piece.left;
            frame.top = piece.top;
            frame.interlaced = piece.interlaced;
            encoder.write_frame(&frame).unwrap();
        }
    }
    out
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn pixel(image: &DecodedImage, x: u32, y: u32) -> [u8; 4] {
    let (width, _, pixels) = image.to_rgba8();
    let at = ((y * width + x) * 4) as usize;
    pixels[at..at + 4].try_into().unwrap()
}

fn stored_order(height: usize) -> Vec<usize> {
    [(0, 8), (4, 8), (2, 4), (1, 2)]
        .into_iter()
        .flat_map(|(start, step)| (start..height).step_by(step))
        .collect()
}

fn interlaced_piece(width: u16, height: u16, colour_of_row: impl Fn(usize) -> u8) -> Piece {
    let indices = stored_order(usize::from(height))
        .into_iter()
        .flat_map(|row| vec![colour_of_row(row); usize::from(width)])
        .collect();
    Piece {
        left: 0,
        top: 0,
        width,
        height,
        interlaced: true,
        indices,
    }
}

fn all_pages(path: &Path) -> Vec<DecodedImage> {
    let mut pages = Vec::new();
    decode_frames(path, |page| {
        pages.push(page.unwrap());
        true
    })
    .unwrap();
    pages
}

#[test]
fn a_frame_past_the_screen_widens_the_canvas_to_hold_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut frame = piece(10, 5, 40, 30, 1);
    for (at, index) in frame.indices.iter_mut().enumerate() {
        *index = if at % 40 < 20 { 1 } else { 2 };
    }
    let path = write(dir.path(), "offset.gif", &gif_bytes((40, 30), vec![frame]));

    let header = read_header_from_path(&path).unwrap();
    assert_eq!((header.width, header.height), (50, 35));
    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (50, 35));
    assert_eq!(pixel(&image, 0, 0)[3], 0);
    assert_eq!(pixel(&image, 9, 20)[3], 0);
    assert_eq!(pixel(&image, 10, 5), GREEN);
    assert_eq!(pixel(&image, 29, 34), GREEN);
    assert_eq!(pixel(&image, 30, 5), BLUE);
    assert_eq!(pixel(&image, 49, 34), BLUE);
    assert_eq!(pixel(&image, 49, 0)[3], 0);
}

#[test]
fn a_later_frame_past_the_screen_gives_every_frame_the_same_canvas() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = gif_bytes(
        (8, 8),
        vec![
            piece(0, 0, 8, 8, 1),
            piece(6, 6, 4, 4, 2),
            piece(0, 0, 2, 2, 0),
        ],
    );
    let path = write(dir.path(), "grows.gif", &bytes);

    let header = read_header_from_path(&path).unwrap();
    assert_eq!((header.width, header.height), (10, 10));
    assert_eq!(frame_count(&path).unwrap(), 3);
    let pages = all_pages(&path);
    assert_eq!(pages.len(), 3);
    for (index, page) in pages.iter().enumerate() {
        assert_eq!((page.width(), page.height()), (10, 10), "page {index}");
        assert_eq!(
            decode_frame(&path, index).unwrap().to_rgba8(),
            page.to_rgba8()
        );
    }
    assert_eq!(pixel(&pages[0], 9, 9), CLEAR);
    assert_eq!(pixel(&pages[1], 9, 9), BLUE);
    assert_eq!(pixel(&pages[1], 0, 0), GREEN);
    assert_eq!(pixel(&pages[2], 0, 0), RED);
    assert_eq!(pixel(&pages[2], 9, 9), BLUE);
}

#[test]
fn a_screen_smaller_than_its_frame_is_read_at_the_frame_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "small_screen.gif",
        &gif_bytes((10, 8), vec![piece(0, 0, 30, 20, 2)]),
    );

    let header = read_header_from_path(&path).unwrap();
    assert_eq!((header.width, header.height), (30, 20));
    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (30, 20));
    assert_eq!(pixel(&image, 29, 19), BLUE);
}

#[test]
fn frames_inside_the_screen_keep_the_screen_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "inside.gif",
        &gif_bytes((12, 9), vec![piece(2, 3, 5, 4, 1), piece(0, 0, 12, 9, 2)]),
    );

    let header = read_header_from_path(&path).unwrap();
    assert_eq!((header.width, header.height), (12, 9));
    let pages = all_pages(&path);
    assert!(pages.iter().all(|p| (p.width(), p.height()) == (12, 9)));
    assert_eq!(pixel(&decode_from_path(&path).unwrap(), 0, 0), CLEAR);
    assert_eq!(pixel(&pages[0], 2, 3), GREEN);
    assert_eq!(pixel(&pages[1], 0, 0), BLUE);
}

fn interlaced_hex_bytes() -> Vec<u8> {
    (0..INTERLACED_4X16.len() / 2)
        .map(|at| u8::from_str_radix(&INTERLACED_4X16[at * 2..at * 2 + 2], 16).unwrap())
        .collect()
}

fn descriptor_at(bytes: &[u8]) -> usize {
    bytes.windows(2).rposition(|w| w == [0x2c, 0]).unwrap()
}

fn flat_twin(bytes: &[u8]) -> Vec<u8> {
    let mut twin = bytes.to_vec();
    twin[descriptor_at(bytes) + 9] &= !0x40;
    twin
}

#[test]
fn an_interlaced_two_colour_frame_the_gif_crate_misreads_as_truncated_converts() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = interlaced_hex_bytes();
    let path = write(dir.path(), "fail4x16.gif", &bytes);
    let twin = write(dir.path(), "flat.gif", &flat_twin(&bytes));

    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (4, 16));
    let (_, _, stored) = decode_from_path(&twin).unwrap().to_rgba8();
    let (_, _, rows) = image.to_rgba8();
    for (stored_row, row) in stored_order(16).into_iter().enumerate() {
        assert_eq!(
            rows[row * 16..row * 16 + 16],
            stored[stored_row * 16..stored_row * 16 + 16],
            "row {row}"
        );
    }
    assert_eq!(all_pages(&path).len(), 1);
    assert_eq!(frame_count(&path).unwrap(), 1);
    assert_eq!(decode_frame(&path, 0).unwrap().to_rgba8(), image.to_rgba8());
}

#[test]
fn interlaced_frames_are_stored_rows_put_back_in_order_for_every_height() {
    let dir = tempfile::tempdir().unwrap();
    for height in [1u16, 2, 3, 4, 5, 7, 8, 9, 16, 17, 19, 33] {
        let rows = |row: usize| (row % 3) as u8;
        let path = write(
            dir.path(),
            "interlaced.gif",
            &gif_bytes((5, height), vec![interlaced_piece(5, height, rows)]),
        );
        let image = decode_from_path(&path).unwrap();
        let page = decode_frame(&path, 0).unwrap();
        for row in 0..usize::from(height) {
            let expected = [RED, GREEN, BLUE][row % 3];
            assert_eq!(
                pixel(&image, 2, row as u32),
                expected,
                "{height} rows, row {row}"
            );
            assert_eq!(
                pixel(&page, 4, row as u32),
                expected,
                "{height} rows, row {row}"
            );
        }
    }
}

#[test]
fn every_frame_of_an_interlaced_animation_is_put_back_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = gif_bytes(
        (6, 19),
        vec![
            interlaced_piece(6, 19, |row| (row % 2) as u8),
            interlaced_piece(6, 19, |row| 1 + (row % 2) as u8),
        ],
    );
    let path = write(dir.path(), "animated.gif", &bytes);

    let pages = all_pages(&path);
    assert_eq!(pages.len(), 2);
    for row in 0..19u32 {
        assert_eq!(pixel(&pages[0], 3, row), [RED, GREEN][(row % 2) as usize]);
        assert_eq!(pixel(&pages[1], 3, row), [GREEN, BLUE][(row % 2) as usize]);
    }
}

#[test]
fn an_interlaced_gif_cut_inside_its_pixel_data_is_still_refused_as_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = gif_bytes(
        (8, 40),
        vec![interlaced_piece(8, 40, |row| (row % 4) as u8)],
    );
    let flat = flat_twin(&bytes);
    let data_start = descriptor_at(&bytes) + 12;
    for cut in [data_start + 1, data_start + 3, data_start + 6] {
        let interlaced = write(dir.path(), "cut.gif", &bytes[..cut]);
        let plain = write(dir.path(), "flat_cut.gif", &flat[..cut]);
        let error = decode_from_path(&interlaced).unwrap_err();
        assert!(matches!(error, ImageError::InvalidImage { .. }), "{error}");
        assert_eq!(
            error.to_string().replace("cut.gif", "x"),
            decode_from_path(&plain)
                .unwrap_err()
                .to_string()
                .replace("flat_cut.gif", "x"),
            "cut at {cut}"
        );
    }
}

#[test]
fn a_gif_with_a_zero_sized_screen_is_read_at_its_frame_size_for_every_target() {
    let dir = tempfile::tempdir().unwrap();
    let frames = (1..4).map(|k| piece(0, 0, 30, 20, k % 3)).collect();
    let path = write(dir.path(), "zero_screen.gif", &gif_bytes((0, 0), frames));

    let header = read_header_from_path(&path).unwrap();
    assert_eq!((header.width, header.height), (30, 20));
    assert_eq!(frame_count(&path).unwrap(), 3);
    let pages = all_pages(&path);
    assert_eq!(pages.len(), 3);
    for page in &pages {
        assert_eq!((page.width(), page.height()), (30, 20));
        for format in [
            EncodeFormat::Png,
            EncodeFormat::Jpeg,
            EncodeFormat::Webp,
            EncodeFormat::Tiff,
            EncodeFormat::Bmp,
            EncodeFormat::Gif,
        ] {
            let bytes = encode_to_memory(format, page, ImageOptions::default()).unwrap();
            let back = iqleb_image::decode_from_memory(&bytes).unwrap();
            assert_eq!((back.width(), back.height()), (30, 20), "{format:?}");
        }
    }
}

#[test]
fn a_gif_whose_screen_and_frames_are_all_empty_is_refused_naming_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = gif_bytes((0, 0), vec![piece(0, 0, 1, 1, 0)]);
    let at = descriptor_at(&bytes);
    bytes[at + 5..at + 9].fill(0);
    let path = write(dir.path(), "empty_frame.gif", &bytes);

    for error in [
        read_header_from_path(&path).unwrap_err(),
        decode_from_path(&path).unwrap_err(),
        decode_frame(&path, 0).unwrap_err(),
        frame_count(&path).unwrap_err(),
        decode_frames(&path, |_| true).unwrap_err(),
    ] {
        let text = error.to_string();
        assert!(text.contains("empty_frame.gif"), "{text}");
        assert!(text.contains("logical screen is empty"), "{text}");
    }
}

fn with_dispose(frames: Vec<(Piece, gif::DisposalMethod, Option<u8>)>) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, 4, 4, &PALETTE).unwrap();
        for (piece, dispose, transparent) in frames {
            let mut frame = gif::Frame::from_indexed_pixels(
                piece.width,
                piece.height,
                piece.indices,
                transparent,
            );
            frame.dispose = dispose;
            encoder.write_frame(&frame).unwrap();
        }
    }
    out
}

#[test]
fn a_transparent_pixel_shows_what_the_previous_frames_disposal_left_behind() {
    use gif::DisposalMethod::{Background, Keep, Previous};
    let dir = tempfile::tempdir().unwrap();
    for (disposal, expected) in [(Keep, BLUE), (Background, CLEAR), (Previous, GREEN)] {
        let bytes = with_dispose(vec![
            (piece(0, 0, 4, 4, 1), Keep, Some(3)),
            (piece(0, 0, 4, 4, 2), disposal, Some(3)),
            (piece(0, 0, 4, 4, 3), Keep, Some(3)),
        ]);
        let path = write(dir.path(), "disposal.gif", &bytes);
        let pages = all_pages(&path);
        assert_eq!(pixel(&pages[0], 1, 1), GREEN);
        assert_eq!(pixel(&pages[1], 1, 1), BLUE);
        assert_eq!(pixel(&pages[2], 1, 1), expected, "{disposal:?}");
    }
}

#[test]
fn a_full_width_frame_below_the_top_of_the_screen_is_placed_by_its_offset() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "band.gif",
        &gif_bytes((6, 8), vec![piece(0, 2, 6, 3, 2)]),
    );

    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (6, 8));
    for (row, expected) in [
        (0, CLEAR),
        (1, CLEAR),
        (2, BLUE),
        (4, BLUE),
        (5, CLEAR),
        (7, CLEAR),
    ] {
        assert_eq!(pixel(&image, 3, row), expected, "row {row}");
    }
}

#[test]
fn a_frame_with_fewer_pixels_than_its_size_is_refused_as_truncated_interlaced_or_not() {
    let dir = tempfile::tempdir().unwrap();
    let short = gif_bytes((4, 8), vec![piece(0, 0, 4, 8, 1)]);
    for interlaced in [false, true] {
        let mut bytes = short.clone();
        let at = descriptor_at(&bytes);
        bytes[at + 7] = 16;
        if interlaced {
            bytes[at + 9] |= 0x40;
        }
        let path = write(dir.path(), "short.gif", &bytes);
        for error in [
            decode_from_path(&path).unwrap_err(),
            decode_frame(&path, 0).unwrap_err(),
            decode_frames(&path, |_| true).unwrap_err(),
        ] {
            assert!(error.to_string().contains("image truncated"), "{error}");
        }
    }
}
