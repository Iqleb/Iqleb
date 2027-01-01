use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

fn zip(name: &str, data: &[u8]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file(name, options).unwrap();
    std::io::Write::write_all(&mut writer, data).unwrap();
    writer.finish().unwrap().into_inner()
}

fn assert_refused(bytes: &[u8]) {
    refused("case.cbz", bytes, OutputFormat::Pdf);
}

fn assert_convert_refused(bytes: &[u8]) {
    let outcome = run("case.cbz", bytes, OutputFormat::Pdf);
    assert!(outcome.converted.is_err(), "{}", bytes.escape_ascii());
}

fn bmp(width: i32, height: i32) -> Vec<u8> {
    let mut out = b"BM".to_vec();
    for value in [58u32, 0, 54, 40] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&[1, 0, 24, 0]);
    out.extend_from_slice(&[0; 24]);
    out.extend_from_slice(&[0x10, 0x20, 0x30, 0]);
    out
}

fn page() -> Vec<u8> {
    bmp(1, 1)
}

#[test]
fn a_whole_comic_converts() {
    let outcome = run("case.cbz", &zip("1.bmp", &page()), OutputFormat::Pdf);
    outcome.converted.unwrap();
    assert!(outcome.output.starts_with(b"%PDF"));
}

#[test]
fn every_truncation_is_refused() {
    let whole = zip("1.bmp", &page());
    for length in 0..whole.len() {
        assert_convert_refused(&whole[..length]);
    }
}

#[test]
fn foreign_and_garbage_content_is_refused() {
    let hostile: [&[u8]; 4] = [b"x", b"plain words\n", b"Rar!\x1a\x07\x00", &[0xFF; 128]];
    for bytes in hostile {
        assert_refused(bytes);
    }
}

#[test]
fn a_comic_without_a_readable_page_is_refused() {
    for name in ["notes.txt", "folder/", "__MACOSX/._1.bmp", ".hidden.bmp"] {
        assert_convert_refused(&zip(name, b""));
    }
}

#[test]
fn damaged_pages_are_refused() {
    for name in ["1.png", "1.jpg", "1.gif", "1.webp", "1.bmp"] {
        for data in [
            &b""[..],
            b"x",
            b"\x89PNG\r\n\x1a\n",
            b"\xff\xd8\xff",
            b"GIF89a",
        ] {
            assert_convert_refused(&zip(name, data));
        }
    }
}

#[test]
fn a_page_declaring_impossible_dimensions_is_refused() {
    for (width, height) in [
        (0, 0),
        (i32::MAX, i32::MAX),
        (i32::MAX, 1),
        (1, i32::MIN),
        (-1, 1),
    ] {
        assert_convert_refused(&zip("1.bmp", &bmp(width, height)));
    }
}

#[test]
fn a_hostile_page_name_returns_a_clean_result() {
    for name in ["../1.bmp", "/1.bmp", "a/../../1.bmp"] {
        run("case.cbz", &zip(name, &page()), OutputFormat::Pdf);
    }
}
