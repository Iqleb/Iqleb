use super::*;

const MAX_MEDIA_BYTES: u64 = 64 * 1024 * 1024;

#[cfg(test)]
thread_local! {
    pub(super) static IMAGE_DECISIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[allow(clippy::too_many_arguments)]
pub(super) fn image_from_object(
    id: ObjectId,
    object: &RawObject<'_>,
    bounds: Option<CanvasRect>,
    budget: &mut PdfBudget<'_>,
    media: &mut BTreeMap<MediaId, EmbeddedMedia>,
    media_bytes: &mut u64,
    omitted: &mut BTreeMap<MediaId, ImageOmission>,
    control: &WorkControl,
) -> Result<Result<(CanvasRect, Image), ImageOmission>, SafetyError> {
    let media_id = MediaId(format!("pdf-image-{}-{}", id.number, id.generation));
    if let Some(reason) = omitted.get(&media_id) {
        return Ok(Err(reason.clone()));
    }
    if media.contains_key(&media_id) {
        let width = dictionary_integer(object.dict, b"/Width", control)?
            .ok_or_else(|| malformed("JPEG image has no Width"))?;
        let height = dictionary_integer(object.dict, b"/Height", control)?
            .ok_or_else(|| malformed("JPEG image has no Height"))?;
        return embed_jpeg(
            media_id,
            width,
            height,
            &[],
            bounds,
            budget,
            media,
            media_bytes,
        )
        .map(Ok);
    }
    #[cfg(test)]
    IMAGE_DECISIONS.set(IMAGE_DECISIONS.get() + 1);
    let names = image_filter_names(dictionary_entry(object.dict, b"/Filter", control)?, control)?;
    let ascii_stages = match names.split_last() {
        Some((&b"/DCTDecode", leading)) => leading
            .iter()
            .map(|name| match *name {
                b"/ASCII85Decode" => Some(StreamFilter::Ascii85),
                b"/ASCIIHexDecode" => Some(StreamFilter::AsciiHex),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
            .filter(|stages| stages.len() <= MAX_STREAM_FILTERS),
        _ => None,
    };
    let (Some(ascii_stages), Some(b"/Image")) = (
        ascii_stages,
        dictionary_entry(object.dict, b"/Subtype", control)?,
    ) else {
        let reason = if names.is_empty() {
            ImageOmission::Unfiltered
        } else {
            ImageOmission::Stored(filter_label(&names))
        };
        omitted.insert(media_id, reason.clone());
        return Ok(Err(reason));
    };
    let width = dictionary_integer(object.dict, b"/Width", control)?
        .ok_or_else(|| malformed("JPEG image has no Width"))?;
    let height = dictionary_integer(object.dict, b"/Height", control)?
        .ok_or_else(|| malformed("JPEG image has no Height"))?;
    let source = object
        .stream
        .ok_or_else(|| malformed("JPEG image has no stream"))?;
    if let Some(reason) = image_mask_omission(object.dict, control)? {
        omitted.insert(media_id, reason.clone());
        return Ok(Err(reason));
    }
    if let Some(decode) = dictionary_entry(object.dict, b"/Decode", control)? {
        let components =
            dictionary_entry(object.dict, b"/ColorSpace", control)?.and_then(color_components);
        if !decode_keeps_colours(decode, components) {
            let reason = ImageOmission::Decode(decode_label(decode));
            omitted.insert(media_id, reason.clone());
            return Ok(Err(reason));
        }
    }
    let mut decoded = Cow::Borrowed(source);
    for (stage, name) in ascii_stages.iter().zip(&names) {
        let mut next = Vec::new();
        match decode_stage(
            *stage,
            StreamOrigin {
                object: id.number,
                page: None,
            },
            None,
            &decoded,
            &mut next,
            budget,
            control,
        ) {
            Ok(()) => decoded = Cow::Owned(next),
            Err(error) if tolerated_content_error(&error) => {
                let reason = ImageOmission::InvalidStage(filter_label(&[*name]));
                omitted.insert(media_id, reason.clone());
                return Ok(Err(reason));
            }
            Err(error) => return Err(error),
        }
    }
    embed_jpeg(
        media_id,
        width,
        height,
        &decoded,
        bounds,
        budget,
        media,
        media_bytes,
    )
    .map(Ok)
}

fn image_filter_names<'a>(
    value: Option<&'a [u8]>,
    control: &WorkControl,
) -> Result<Vec<&'a [u8]>, SafetyError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    let first = lexer.syntax_token(control)?;
    let array = first == Some(b"[");
    let mut token = if array {
        lexer.syntax_token(control)?
    } else {
        first
    };
    let mut names = Vec::new();
    while let Some(name) = token {
        if name == b"]" || names.len() > MAX_STREAM_FILTERS {
            break;
        }
        names.push(name);
        if !array {
            break;
        }
        token = lexer.syntax_token(control)?;
    }
    Ok(names)
}

fn image_mask_omission(
    dictionary: &[u8],
    control: &WorkControl,
) -> Result<Option<ImageOmission>, SafetyError> {
    let entry = |key: &[u8]| -> Result<&[u8], SafetyError> {
        Ok(dictionary_entry(dictionary, key, control)?.map_or(&b"null"[..], <[u8]>::trim_ascii))
    };
    let (soft, mask, in_data) = (entry(b"/SMask")?, entry(b"/Mask")?, entry(b"/SMaskInData")?);
    Ok(if soft != b"null" {
        Some(ImageOmission::SoftMask)
    } else if mask.starts_with(b"[") {
        Some(ImageOmission::ColourKeyMask)
    } else if mask != b"null" {
        Some(ImageOmission::StencilMask)
    } else if !matches!(in_data, b"null" | b"0") {
        Some(ImageOmission::SoftMaskInData)
    } else {
        None
    })
}

pub(super) fn decode_label(decode: &[u8]) -> String {
    decode
        .iter()
        .map(|byte| char::from(*byte))
        .filter(|character| !character.is_control())
        .take(64)
        .collect()
}

pub(super) fn decode_keeps_colours(decode: &[u8], components: Option<usize>) -> bool {
    let Some(inner) = decode
        .trim_ascii()
        .strip_prefix(b"[")
        .and_then(|rest| rest.strip_suffix(b"]"))
    else {
        return false;
    };
    let values = inner
        .split(|byte| byte.is_ascii_whitespace())
        .filter(|token| !token.is_empty())
        .map(|token| std::str::from_utf8(token).ok()?.parse::<f64>().ok())
        .collect::<Option<Vec<_>>>();
    let Some(values) = values else {
        return false;
    };
    if values.is_empty() {
        return true;
    }
    let needed = components.map_or(values.len(), |count| count * 2);
    let pairs = |first: f64| {
        values[..needed]
            .iter()
            .enumerate()
            .all(|(index, value)| *value == if index % 2 == 0 { first } else { 1.0 - first })
    };
    needed.is_multiple_of(2)
        && values.len() >= needed
        && (pairs(0.0) || (components == Some(4) && pairs(1.0)))
}

fn filter_label(names: &[&[u8]]) -> String {
    names
        .iter()
        .map(|name| {
            String::from_utf8_lossy(name.strip_prefix(b"/").unwrap_or(name))
                .chars()
                .filter(|character| !character.is_control())
                .take(64)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn embed_jpeg(
    media_id: MediaId,
    width: i64,
    height: i64,
    source: &[u8],
    bounds: Option<CanvasRect>,
    budget: &mut PdfBudget<'_>,
    media: &mut BTreeMap<MediaId, EmbeddedMedia>,
    media_bytes: &mut u64,
) -> Result<(CanvasRect, Image), SafetyError> {
    if width <= 0 || height <= 0 || width > 32_768 || height > 32_768 {
        return Err(SafetyError::limit(
            "pdf-image",
            "image dimensions",
            width.unsigned_abs().max(height.unsigned_abs()),
            32_768,
        ));
    }
    if !media.contains_key(&media_id) {
        let next = media_bytes.saturating_add(source.len() as u64);
        if next > MAX_MEDIA_BYTES {
            return Err(SafetyError::limit(
                "pdf-image",
                "retained image bytes",
                next,
                MAX_MEDIA_BYTES,
            ));
        }
        budget.retain(source.len() as u64)?;
        media.insert(
            media_id.clone(),
            EmbeddedMedia {
                media_type: "image/jpeg".to_owned(),
                bytes: source.to_vec(),
            },
        );
        *media_bytes = next;
    }
    let fallback_bounds = CanvasRect {
        x_emu: 0,
        y_emu: 0,
        width_emu: points_to_emu(width as f64)?,
        height_emu: points_to_emu(height as f64)?,
    };
    let bounds = bounds.unwrap_or(fallback_bounds);
    Ok((
        bounds,
        Image {
            media: media_id,
            alt_text: None,
            description: None,
            size: Some(CanvasSize {
                width_emu: bounds.width_emu,
                height_emu: bounds.height_emu,
            }),
            flip_horizontal: false,
            flip_vertical: false,
            rotation_degrees: 0,
        },
    ))
}

pub(super) fn image_covers_page(bounds: &CanvasRect, canvas: CanvasSize) -> bool {
    bounds.x_emu <= canvas.width_emu / 20
        && bounds.y_emu <= canvas.height_emu / 20
        && bounds.width_emu >= canvas.width_emu * 9 / 10
        && bounds.height_emu >= canvas.height_emu * 9 / 10
}

pub(super) fn next_inline_image(
    bytes: &[u8],
    control: &WorkControl,
) -> Result<Option<usize>, SafetyError> {
    let mut from = 0;
    while let Some(offset) = find_subslice_checked(&bytes[from..], b"BI", control)? {
        let at = from + offset;
        if at > 0
            && bytes[at - 1].is_ascii_whitespace()
            && bytes.get(at + 2).is_none_or(|byte| is_pdf_delimiter(*byte))
        {
            return Ok(Some(at));
        }
        from = at + 1;
    }
    Ok(None)
}

pub(super) fn first_filter<'a>(
    value: Option<&'a [u8]>,
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    let first = lexer.syntax_token(control)?;
    if first == Some(b"[") {
        lexer.syntax_token(control)
    } else {
        Ok(first)
    }
}

pub(super) fn plausible_after_inline_image(rest: &[u8]) -> bool {
    let mut depth = 0usize;
    let mut escaped = false;
    for (index, &byte) in rest.iter().enumerate() {
        if depth == 0
            && byte == b'I'
            && rest.get(index + 1) == Some(&b'D')
            && rest
                .get(index + 2)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            && index > 0
            && rest[index - 1].is_ascii_whitespace()
        {
            return true;
        }
        if depth > 0 {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'(' {
                depth += 1;
            } else if byte == b')' {
                depth -= 1;
            }
        } else if byte == b'(' {
            depth = 1;
        } else if !(byte.is_ascii_whitespace() || byte == 0 || (0x20..0x7f).contains(&byte)) {
            return false;
        }
    }
    true
}

pub(super) fn color_components(value: &[u8]) -> Option<usize> {
    let name = value
        .strip_prefix(b"[")
        .map_or(value, |inner| inner.trim_ascii_start());
    let end = name[1.min(name.len())..]
        .iter()
        .position(|byte| is_pdf_delimiter(*byte))
        .map_or(name.len(), |position| position + 1);
    match &name[..end] {
        b"/G" | b"/DeviceGray" | b"/CalGray" | b"/I" | b"/Indexed" => Some(1),
        b"/RGB" | b"/DeviceRGB" | b"/CalRGB" => Some(3),
        b"/CMYK" | b"/DeviceCMYK" => Some(4),
        _ => None,
    }
}

pub(super) fn single_filter(
    value: Option<&[u8]>,
    filter: &[u8],
    control: &WorkControl,
) -> Result<bool, SafetyError> {
    let Some(value) = value else {
        return Ok(false);
    };
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    let first = lexer.syntax_token(control)?;
    let single = if first == Some(b"[") {
        lexer.syntax_token(control)? == Some(filter) && lexer.syntax_token(control)? == Some(b"]")
    } else {
        first == Some(filter)
    };
    Ok(single && lexer.syntax_token(control)?.is_none())
}
