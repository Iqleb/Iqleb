use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};

use image::{DynamicImage, ImageFormat, ImageReader, Rgba, RgbaImage};
use iqleb_image::{decode_failure_text, is_read_failure};

const EIO: i32 = 5;

struct FailsAfter {
    data: Cursor<Vec<u8>>,
    left: usize,
}

impl Read for FailsAfter {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Err(io::Error::from_raw_os_error(EIO));
        }
        let take = buf.len().min(self.left);
        let read = self.data.read(&mut buf[..take])?;
        self.left -= read;
        Ok(read)
    }
}

impl Seek for FailsAfter {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.data.seek(to)
    }
}

fn encoded(format: ImageFormat) -> Vec<u8> {
    let image: DynamicImage = RgbaImage::from_fn(40, 40, |x, y| {
        Rgba([(x * 6) as u8, (y * 6) as u8, (x * y) as u8, 255])
    })
    .into();
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn read_error(format: ImageFormat, keep: usize) -> image::ImageError {
    let data = encoded(format);
    let reader = FailsAfter {
        data: Cursor::new(data),
        left: keep,
    };
    ImageReader::with_format(BufReader::new(reader), format)
        .decode()
        .expect_err("the read fails before the end")
}

#[test]
fn an_operating_system_read_error_is_not_called_damage() {
    for (format, name) in [
        (ImageFormat::Png, "PNG"),
        (ImageFormat::Jpeg, "JPEG"),
        (ImageFormat::Gif, "GIF"),
        (ImageFormat::WebP, "WebP"),
        (ImageFormat::Tiff, "TIFF"),
        (ImageFormat::Bmp, "BMP"),
    ] {
        for keep in [0, 1, 4, 8, 16, 29, 40] {
            let error = read_error(format, keep);
            assert!(
                is_read_failure(&error),
                "{name} after {keep} bytes: {error:?}"
            );
            assert!(
                decode_failure_text(&error)
                    .contains(&io::Error::from_raw_os_error(EIO).to_string()),
                "{name} after {keep} bytes: {error}"
            );
        }
    }
}

#[test]
fn a_cut_file_and_a_decoder_complaint_are_not_read_failures() {
    let early = image::ImageError::IoError(io::ErrorKind::UnexpectedEof.into());
    assert!(!is_read_failure(&early));
    let decoding = image::ImageError::Decoding(image::error::DecodingError::new(
        ImageFormat::Png.into(),
        "Corrupt deflate stream",
    ));
    assert!(!is_read_failure(&decoding));
}
