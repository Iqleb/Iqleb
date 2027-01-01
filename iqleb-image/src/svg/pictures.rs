use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, ImageFormat};
use usvg::roxmltree::Node;
use usvg::ImageKind;

use crate::guard::{self, Decoding};
use crate::ImageError;

pub const MAX_SVG_PICTURES: usize = 32;
pub const MAX_SVG_PICTURE_HREF_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_SVG_PICTURE_PIXELS: u64 = 32 * 1024 * 1024;
const COPIES_AT_DECODE: u64 = 2;

fn refuse(source: &str, reason: impl Into<String>) -> ImageError {
    ImageError::UnsupportedSvg {
        path: source.to_string(),
        reason: reason.into(),
    }
}

#[derive(Default)]
pub(super) struct Tally {
    count: usize,
    href_bytes: usize,
}

pub(super) fn used_ids<'a>(descendants: impl Iterator<Item = Node<'a, 'a>>) -> HashSet<&'a str> {
    descendants
        .filter(|node| node.is_element() && node.tag_name().name() == "use")
        .flat_map(|node| node.attributes())
        .filter(|attribute| attribute.name() == "href")
        .filter_map(|attribute| attribute.value().trim().strip_prefix('#'))
        .collect()
}

pub(super) fn check_href(
    element: Node,
    value: &str,
    source: &str,
    tally: &mut Tally,
    used: &HashSet<&str>,
) -> Result<(), ImageError> {
    if repeated(element, used) {
        return Err(refuse(
            source,
            "it repeats an embedded picture through <use>, <symbol> or <marker>, which Iqleb does not render; place each picture once",
        ));
    }
    let payload = value
        .trim()
        .split_once(',')
        .filter(|(head, _)| is_embedded_head(head))
        .map(|(_, payload)| payload)
        .ok_or_else(|| {
            refuse(
                source,
                "its picture is not an embedded data:image/png, jpeg, gif or webp URI with base64 data; Iqleb draws only those",
            )
        })?;
    if !payload.bytes().all(|byte| {
        byte.is_ascii_alphanumeric()
            || matches!(byte, b'+' | b'/' | b'=')
            || byte.is_ascii_whitespace()
    }) {
        return Err(refuse(source, "its embedded picture is not valid base64"));
    }
    tally.count += 1;
    tally.href_bytes = tally.href_bytes.saturating_add(value.len());
    if tally.count > MAX_SVG_PICTURES {
        return Err(refuse(
            source,
            format!("it embeds more than {MAX_SVG_PICTURES} pictures"),
        ));
    }
    if tally.href_bytes > MAX_SVG_PICTURE_HREF_BYTES {
        return Err(refuse(
            source,
            format!(
                "its embedded pictures hold more than {} of data",
                guard::human_bytes(MAX_SVG_PICTURE_HREF_BYTES as u64)
            ),
        ));
    }
    Ok(())
}

fn is_embedded_head(head: &str) -> bool {
    let lower = head.to_ascii_lowercase();
    ["png", "jpeg", "gif", "webp"]
        .iter()
        .any(|kind| lower == format!("data:image/{kind};base64"))
}

fn repeated(element: Node, used: &HashSet<&str>) -> bool {
    element.ancestors().any(|node| {
        node.is_element()
            && (matches!(node.tag_name().name(), "marker" | "symbol")
                || node.attribute("id").is_some_and(|id| used.contains(id)))
    })
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Held {
    pub pixels: u64,
    pub encoded_bytes: u64,
}

#[derive(Default)]
struct State {
    count: usize,
    held: Held,
    refusal: Option<ImageError>,
}

pub(super) struct Pictures {
    source: String,
    state: Arc<Mutex<State>>,
}

impl Pictures {
    pub(super) fn new(source: &str) -> Self {
        Pictures {
            source: source.to_string(),
            state: Arc::default(),
        }
    }

    pub(super) fn resolvers(&self) -> usvg::Resolvers<'static> {
        let data_state = Arc::clone(&self.state);
        let string_state = Arc::clone(&self.state);
        let data_source = self.source.clone();
        let string_source = self.source.clone();
        usvg::Resolvers {
            image_href: usvg::ImageHrefResolver {
                resolve_data: Box::new(move |mime, data, _, _| {
                    let mut state = data_state.lock().unwrap_or_else(PoisonError::into_inner);
                    match admit(&data_source, &mut state, mime, &data) {
                        Ok(kind) => Some(kind),
                        Err(error) => {
                            state.refusal.get_or_insert(error);
                            None
                        }
                    }
                }),
                resolve_string: Box::new(move |_, _, _| {
                    let mut state = string_state.lock().unwrap_or_else(PoisonError::into_inner);
                    state.refusal.get_or_insert_with(|| {
                        refuse(&string_source, "it references a resource outside the file")
                    });
                    None
                }),
            },
        }
    }

    pub(super) fn finish(self) -> Result<Held, ImageError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match state.refusal.take() {
            Some(error) => Err(error),
            None => Ok(state.held),
        }
    }
}

fn admit(
    source: &str,
    state: &mut State,
    mime: &str,
    data: &[u8],
) -> Result<ImageKind, ImageError> {
    let format = match mime {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/gif" => ImageFormat::Gif,
        "image/webp" => ImageFormat::WebP,
        _ => {
            return Err(refuse(
                source,
                "its picture is not a PNG, JPEG, GIF or WebP",
            ))
        }
    };
    state.count += 1;
    if state.count > MAX_SVG_PICTURES {
        return Err(refuse(
            source,
            format!("it draws more than {MAX_SVG_PICTURES} embedded pictures"),
        ));
    }
    if image::guess_format(data).ok() != Some(format) {
        return Err(refuse(
            source,
            format!("an embedded picture says it is {mime} but its data is not"),
        ));
    }
    if animated(data, format) {
        return Err(refuse(
            source,
            "it embeds an animated picture, which Iqleb does not render",
        ));
    }
    let unreadable =
        |error: ImageError| refuse(source, format!("an embedded picture is refused: {error}"));
    let header = crate::read_header_from_memory(data).map_err(unreadable)?;
    let pixels = u64::from(header.width) * u64::from(header.height);
    state.held.pixels = state.held.pixels.saturating_add(pixels);
    if state.held.pixels > MAX_SVG_PICTURE_PIXELS {
        return Err(refuse(
            source,
            format!(
                "its embedded pictures hold more than {} pixels in all",
                crate::grouped(u32::try_from(MAX_SVG_PICTURE_PIXELS).unwrap_or(u32::MAX))
            ),
        ));
    }
    let needed =
        guard::estimated_decode_bytes(header.width, header.height).saturating_mul(COPIES_AT_DECODE);
    let limit = guard::decode_alloc_bytes(Decoding::Still(Some(ImageFormat::Png)));
    if needed > limit {
        return Err(refuse(
            source,
            format!(
                "an embedded picture of {} x {} pixels needs {} to decode, above the {} limit",
                crate::grouped(header.width),
                crate::grouped(header.height),
                guard::human_bytes(needed),
                guard::human_bytes(limit)
            ),
        ));
    }
    let (width, height, rgba) = crate::decode_from_memory(data)
        .map_err(unreadable)?
        .to_rgba8();
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::NoFilter)
        .write_image(&rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|error| refuse(source, format!("an embedded picture is refused: {error}")))?;
    state.held.encoded_bytes = state.held.encoded_bytes.saturating_add(png.len() as u64);
    Ok(ImageKind::PNG(Arc::new(png)))
}

fn animated(data: &[u8], format: ImageFormat) -> bool {
    match format {
        ImageFormat::Png => png_chunks(data).any(|kind| kind == *b"acTL"),
        ImageFormat::WebP => {
            data.get(12..16) == Some(b"VP8X") && data.get(20).is_some_and(|flags| flags & 0x02 != 0)
        }
        ImageFormat::Gif => {
            let Ok(mut decoder) = gif::DecodeOptions::new().read_info(data) else {
                return false;
            };
            let mut frames = 0;
            while let Ok(Some(_)) = decoder.next_frame_info() {
                frames += 1;
                if frames > 1 {
                    return true;
                }
            }
            false
        }
        _ => false,
    }
}

fn png_chunks(data: &[u8]) -> impl Iterator<Item = [u8; 4]> + '_ {
    let mut at = 8usize;
    std::iter::from_fn(move || {
        let head = data.get(at..at + 8)?;
        let length = u32::from_be_bytes(head[..4].try_into().ok()?) as usize;
        let kind: [u8; 4] = head[4..].try_into().ok()?;
        at = at.checked_add(12)?.checked_add(length)?;
        (kind != *b"IDAT").then_some(kind)
    })
}
