use std::io::{BufReader, Cursor};
use std::path::Path;

use image::ImageReader;

use crate::gif_extensions::{Lenient, StrayBytes};
use crate::png_exif::{self, Trailing};
use crate::{DecodeFormat, ImageError};

pub(super) const MEMORY_SOURCE: &str = "<input>";

pub(super) type PathReader = ImageReader<BufReader<Lenient<std::fs::File>>>;

pub(super) type MemoryReader<'a> = ImageReader<Cursor<&'a [u8]>>;

pub(super) fn open_path_as(
    path: &Path,
    format: DecodeFormat,
) -> Result<(PathReader, String, DecodeFormat, Trailing, StrayBytes), ImageError> {
    let display = path.display().to_string();
    let file = std::fs::File::open(path).map_err(|source| ImageError::Read {
        path: display.clone(),
        source,
    })?;
    let trailing = if format == DecodeFormat::Png {
        png_exif::trailing_exif(&mut &file).map_err(|source| ImageError::Read {
            path: display.clone(),
            source,
        })?
    } else {
        Trailing::default()
    };
    let image_format = format
        .image_format()
        .ok_or_else(|| crate::unsupported_input(path))?;
    let lenient = Lenient::new(file, image_format);
    let strays = lenient.strays();
    Ok((
        ImageReader::with_format(BufReader::new(lenient), image_format),
        display,
        format,
        trailing,
        strays,
    ))
}

pub(super) fn open_memory(
    bytes: &[u8],
) -> Result<(MemoryReader<'_>, &'static str, Trailing), ImageError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|source| ImageError::InvalidImageData {
            format: "unknown",
            source: image::ImageError::IoError(source),
        })?;
    if reader.format().is_none() && crate::format::has_tga_footer(bytes) {
        reader.set_format(image::ImageFormat::Tga);
    }
    if bytes.starts_with(b"II\x2b\0") || bytes.starts_with(b"MM\0\x2b") {
        reader.set_format(image::ImageFormat::Tiff);
    }
    let format = reader
        .format()
        .map(|f| f.extensions_str()[0])
        .unwrap_or("unknown");
    let trailing = png_exif::trailing_exif(&mut Cursor::new(bytes)).unwrap_or_default();
    Ok((reader, format, trailing))
}

pub(super) fn invalid_file(
    source: &str,
    format: DecodeFormat,
) -> impl Fn(image::ImageError) -> ImageError + '_ {
    move |e| crate::invalid_image(source, format, e)
}

pub(super) fn invalid_data(format: &'static str) -> impl Fn(image::ImageError) -> ImageError {
    move |source| ImageError::InvalidImageData { format, source }
}
