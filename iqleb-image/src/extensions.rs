use std::path::Path;

use crate::ImageError;

pub const DECODE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "jfif", "bmp", "tif", "tiff", "webp", "gif", "tga", "pbm", "pgm", "ppm",
    "pnm", "pam", "qoi", "ico", "icns",
];

pub const ENCODE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "bmp", "tiff", "webp", "gif", "tga", "pgm", "ppm", "pnm", "pam", "qoi", "ico",
    "icns",
];

pub(crate) fn extension_sentence(exts: &[&str]) -> String {
    match exts {
        [] => String::new(),
        [one] => format!(".{one}"),
        [.., last] => {
            let head = exts[..exts.len() - 1]
                .iter()
                .map(|e| format!(".{e}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{head} and .{last}")
        }
    }
}

pub(crate) fn unsupported_input(path: &Path) -> ImageError {
    ImageError::UnsupportedInput {
        path: path.display().to_string(),
        supported: extension_sentence(DECODE_EXTENSIONS),
    }
}
