use std::io::Read;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use iqleb_core::{convert, convert_to_writer, ConvertOptions, OutputFormat};

const CAMERA: &[u8] = b"Exif\0\0II*\0\x08\0\0\0\0\0\0\0\0\0a camera at 51.5007 N";

fn plain_jpeg() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(RgbImage::from_pixel(4, 2, Rgb([210, 40, 40])))
        .write_to(&mut out, ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

fn photo() -> Vec<u8> {
    let plain = plain_jpeg();
    let mut out = plain[..2].to_vec();
    out.extend([0xFF, 0xE1, 0, (CAMERA.len() + 2) as u8]);
    out.extend(CAMERA);
    out.extend(&plain[2..]);
    out
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for group in bytes.chunks(3) {
        let bits = group
            .iter()
            .chain(&[0, 0])
            .take(3)
            .fold(0, |bits, byte| bits << 8 | usize::from(*byte));
        for place in 0..4 {
            out.push(if place <= group.len() {
                ALPHABET[bits >> (18 - 6 * place) & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

fn options(to: OutputFormat, strip: bool) -> ConvertOptions {
    let mut options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    options.image = options.image.with_strip_metadata(strip);
    options
}

fn converted(input: &Path, to: OutputFormat, strip: bool) -> PathBuf {
    let output = input.with_file_name(format!("out-{strip}.{}", to.extension()));
    convert(input, &output, &options(to, strip), |_| {}).unwrap();
    output
}

fn holds(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

fn check(output: &Path, strip: bool) {
    let name = output.display();
    let bytes = std::fs::read(output).unwrap();
    let expected = if strip { plain_jpeg() } else { photo() };
    if output.extension().unwrap() == "html" {
        assert!(holds(&bytes, base64(&expected).as_bytes()), "{name}");
        return;
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut pictures = 0;
    for index in 0..archive.len() {
        let mut part = Vec::new();
        archive
            .by_index(index)
            .unwrap()
            .read_to_end(&mut part)
            .unwrap();
        if part.starts_with(&[0xFF, 0xD8]) {
            assert!(part == expected, "{name}");
            pictures += 1;
        }
    }
    assert_eq!(pictures, 1, "{name}");
}

fn html_with_photo(directory: &Path) -> PathBuf {
    let input = directory.join("photo.html");
    let source = base64(&photo());
    std::fs::write(
        &input,
        format!("<p>a</p><img src='data:image/jpeg;base64,{source}' alt='A'><p>b</p>"),
    )
    .unwrap();
    input
}

fn docx_with_photo(directory: &Path) -> PathBuf {
    let input = directory.join("photo.docx");
    convert(
        &html_with_photo(directory),
        &input,
        &options(OutputFormat::Docx, false),
        |_| {},
    )
    .unwrap();
    input
}

fn pdf_with_photo(directory: &Path) -> PathBuf {
    let input = directory.join("photo.pdf");
    let photo = photo();
    let content = "BT /F1 12 Tf 50 700 Td (A line of text) Tj ET q 200 0 0 100 50 500 cm /Im1 Do Q";
    let mut bytes = format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> /XObject << /Im1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n\
5 0 obj\n<< /Type /XObject /Subtype /Image /Width 4 /Height 2 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        content.len(),
        photo.len(),
    )
    .into_bytes();
    bytes.extend(photo);
    bytes.extend(b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    std::fs::write(&input, bytes).unwrap();
    input
}

#[test]
fn a_photo_in_a_web_page_loses_its_place_in_word() {
    let directory = tempfile::tempdir().unwrap();
    let input = html_with_photo(directory.path());
    check(&converted(&input, OutputFormat::Docx, true), true);
}

#[test]
fn a_photo_in_a_word_document_loses_its_place_in_every_target() {
    let directory = tempfile::tempdir().unwrap();
    let input = docx_with_photo(directory.path());
    for to in [OutputFormat::Odt, OutputFormat::Epub, OutputFormat::Html] {
        check(&converted(&input, to, true), true);
    }
}

#[test]
fn a_photo_in_a_pdf_loses_its_place_in_every_target() {
    let directory = tempfile::tempdir().unwrap();
    let input = pdf_with_photo(directory.path());
    for to in [
        OutputFormat::Docx,
        OutputFormat::Html,
        OutputFormat::Epub,
        OutputFormat::Pptx,
    ] {
        check(&converted(&input, to, true), true);
    }
}

#[test]
fn a_photo_in_an_email_loses_its_place() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("photo.eml");
    std::fs::write(
        &input,
        format!(
            "From: a@example.com\r\nSubject: s\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/related; boundary=b\r\n\r\n\
--b\r\nContent-Type: text/html\r\n\r\n<p>a</p><img src=\"cid:one\">\r\n\
--b\r\nContent-Type: image/jpeg\r\nContent-ID: <one>\r\n\
Content-Transfer-Encoding: base64\r\n\r\n{}\r\n--b--\r\n",
            base64(&photo())
        ),
    )
    .unwrap();
    check(&converted(&input, OutputFormat::Html, true), true);
    let mut out = Vec::new();
    convert_to_writer(&input, &options(OutputFormat::Html, true), &mut out, |_| {}).unwrap();
    assert!(holds(&out, base64(&plain_jpeg()).as_bytes()));
}

#[test]
fn a_photo_loses_its_place_on_standard_output() {
    let directory = tempfile::tempdir().unwrap();
    let input = docx_with_photo(directory.path());
    let mut out = Vec::new();
    convert_to_writer(&input, &options(OutputFormat::Html, true), &mut out, |_| {}).unwrap();
    assert!(holds(&out, base64(&plain_jpeg()).as_bytes()));
}

#[test]
fn a_photo_is_copied_as_it_is_without_the_flag() {
    let directory = tempfile::tempdir().unwrap();
    let word = docx_with_photo(directory.path());
    check(&word, false);
    for to in [OutputFormat::Odt, OutputFormat::Epub, OutputFormat::Html] {
        check(&converted(&word, to, false), false);
    }
    let pdf = pdf_with_photo(directory.path());
    for to in [
        OutputFormat::Docx,
        OutputFormat::Html,
        OutputFormat::Epub,
        OutputFormat::Pptx,
    ] {
        check(&converted(&pdf, to, false), false);
    }
}

#[test]
fn a_pdf_made_from_a_presentation_never_carries_the_place() {
    let directory = tempfile::tempdir().unwrap();
    let deck = converted(&pdf_with_photo(directory.path()), OutputFormat::Pptx, false);
    let output = converted(&deck, OutputFormat::Pdf, false);
    assert!(!holds(&std::fs::read(&output).unwrap(), &CAMERA[20..]));
}
