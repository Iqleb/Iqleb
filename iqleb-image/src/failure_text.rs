use crate::{end_supply, integrity, DecodeFormat, ImageError};

pub fn empty_axis_text(width: u32, height: u32) -> String {
    let axis = if width == 0 { "width" } else { "height" };
    format!("it declares a {axis} of 0 px ({width}×{height})")
}

pub fn decode_failure_text(source: &image::ImageError) -> String {
    if ends_early(source) {
        "the file is truncated or empty".to_string()
    } else if let Some(chunk) = checksum_mismatch_chunk(source) {
        format!(
            "the checksum (CRC) of the {chunk} chunk does not match its data; the file is damaged"
        )
    } else if crate::png_decoder::is_adler32_mismatch(source) {
        "the zlib checksum (Adler-32) of the image data does not match; the file is damaged"
            .to_string()
    } else {
        plain_chunk_types(&source.to_string())
    }
}

pub fn damaged_text(format: &str, source: &image::ImageError) -> String {
    if ends_early(source) || source.to_string().contains("file is truncated") {
        "the file is truncated or empty".to_string()
    } else if let Some(sentence) = own_sentence(source) {
        sentence
    } else {
        format!("the {format} data is damaged")
    }
}

pub fn is_read_failure(source: &image::ImageError) -> bool {
    matches!(source, image::ImageError::IoError(_)) && !ends_early(source)
}

#[derive(Debug)]
struct Authored(String);

impl std::fmt::Display for Authored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Authored {}

pub(crate) fn authored(
    format: impl Into<image::error::ImageFormatHint>,
    message: impl Into<String>,
) -> image::ImageError {
    image::ImageError::Decoding(image::error::DecodingError::new(
        format.into(),
        Authored(message.into()),
    ))
}

fn own_sentence(source: &image::ImageError) -> Option<String> {
    let image::ImageError::Decoding(error) = source else {
        return None;
    };
    let cause = std::error::Error::source(error)?.downcast_ref::<Authored>()?;
    Some(cause.0.clone())
}

const CHUNK_DEBUG_START: &str = "ChunkType { type: ";

pub fn checksum_mismatch_chunk(source: &image::ImageError) -> Option<String> {
    let image::ImageError::Decoding(error) = source else {
        return None;
    };
    if error.format_hint() != image::error::ImageFormatHint::Exact(image::ImageFormat::Png) {
        return None;
    }
    let text = error.to_string();
    let (_, tail) = text.split_once("CRC error: ")?;
    let (_, tail) = tail.split_once(CHUNK_DEBUG_START)?;
    let name = tail.split_once(',')?.0;
    (name.len() == 4 && name.bytes().all(|byte| byte.is_ascii_alphabetic()))
        .then(|| name.to_string())
}

fn plain_chunk_types(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(CHUNK_DEBUG_START) {
        let after = &rest[start + CHUNK_DEBUG_START.len()..];
        let Some((name, tail)) = after.split_once(", critical:") else {
            break;
        };
        let Some((_, tail)) = tail.split_once('}') else {
            break;
        };
        out.push_str(&rest[..start]);
        out.extend(
            name.chars()
                .map(|c| if c.is_ascii_alphabetic() { c } else { '?' }),
        );
        rest = tail;
    }
    out.push_str(rest);
    out
}

pub fn os_failure_text(source: &image::ImageError) -> Option<String> {
    let image::ImageError::IoError(error) = source else {
        return None;
    };
    let text = match error.raw_os_error() {
        Some(code) => std::io::Error::from_raw_os_error(code).to_string(),
        None => error.to_string(),
    };
    let code = text
        .strip_suffix(')')?
        .rsplit_once("(os error ")?
        .1
        .parse()
        .ok()?;
    (text == std::io::Error::from_raw_os_error(code).to_string()).then_some(text)
}

pub(crate) fn ends_early(source: &image::ImageError) -> bool {
    match source {
        image::ImageError::IoError(error) => error.kind() == std::io::ErrorKind::UnexpectedEof,
        image::ImageError::Decoding(error) => {
            let gif_end = std::error::Error::source(error)
                .and_then(|inner| inner.downcast_ref::<gif::DecodingError>())
                .is_some_and(|inner| matches!(inner, gif::DecodingError::UnexpectedEof));
            gif_end
                || (error.format_hint()
                    == image::error::ImageFormatHint::Exact(image::ImageFormat::Jpeg)
                    && error.to_string().contains("I/O errors Not enough bytes"))
        }
        _ => false,
    }
}

pub(crate) fn invalid_image(
    path: &str,
    format: DecodeFormat,
    source: image::ImageError,
) -> ImageError {
    let mut head = [0u8; 16];
    let read = std::fs::File::open(path)
        .and_then(|mut file| std::io::Read::read(&mut file, &mut head))
        .unwrap_or(0);
    match DecodeFormat::from_signature(&head[..read]) {
        Some(actual) if actual != format => ImageError::WrongExtension {
            path: path.to_string(),
            expected: format.label(),
            actual: actual.label(),
            extension: actual.extension(),
        },
        _ => ImageError::InvalidImage {
            path: path.to_string(),
            format: format.label(),
            source: if integrity::webp_cut_short(path, &head[..read], &source)
                || format
                    .image_format()
                    .is_some_and(|known| end_supply::cut_short(path, known))
            {
                image::ImageError::IoError(std::io::ErrorKind::UnexpectedEof.into())
            } else {
                source
            },
        },
    }
}

pub(crate) fn own_io(kind: std::io::ErrorKind, message: impl Into<String>) -> std::io::Error {
    std::io::Error::new(kind, Authored(message.into()))
}

pub fn own_io_text(source: &image::ImageError) -> Option<String> {
    let image::ImageError::IoError(error) = source else {
        return None;
    };
    let authored = error.get_ref()?.downcast_ref::<Authored>()?;
    Some(authored.0.clone())
}
