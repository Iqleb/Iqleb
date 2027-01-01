use super::super::docx_write::{jpeg_dimensions, png_dimensions};
use super::super::model::strip_link_scheme;

const EMU_PER_PIXEL: i64 = 9_525;

pub(super) struct DataImage {
    pub media_type: &'static str,
    pub bytes: Vec<u8>,
    pub width_emu: i64,
    pub height_emu: i64,
}

pub(super) fn parse_data_image(source: &str) -> Option<DataImage> {
    let source = source.trim_matches(|c: char| c.is_ascii_whitespace());
    let (header, payload) = strip_link_scheme(source, "data:")?.split_once(',')?;
    let header = header.to_ascii_lowercase();
    let mut parts = header.split(';').map(str::trim);
    let media_type = match parts.next()? {
        "image/png" => "image/png",
        "image/jpeg" | "image/jpg" => "image/jpeg",
        _ => return None,
    };
    if !parts.any(|part| part == "base64") {
        return None;
    }
    let bytes = decode_base64(payload)?;
    let (width, height) = if media_type == "image/png" {
        png_dimensions(&bytes)?
    } else {
        let (width, height) = jpeg_dimensions(&bytes)?;
        (u32::from(width), u32::from(height))
    };
    Some(DataImage {
        media_type,
        bytes,
        width_emu: i64::from(width) * EMU_PER_PIXEL,
        height_emu: i64::from(height) * EMU_PER_PIXEL,
    })
}

fn decode_base64(payload: &str) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let mut accumulator = 0u32;
    let mut bits = 0u32;
    let mut padding = 0usize;
    for byte in payload.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return None;
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        accumulator = (accumulator << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((accumulator >> bits) as u8);
            accumulator &= (1 << bits) - 1;
        }
    }
    (padding <= 2 && bits < 6).then_some(output)
}
