use super::*;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

const MAX_METADATA_REFERENCE_HOPS: usize = 8;

pub(super) fn extract_metadata<'a>(
    bytes: &'a [u8],
    objects: &BTreeMap<ObjectId, RawObject<'a>>,
    catalog: &[u8],
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(Metadata, Vec<Diagnostic>), SafetyError> {
    control.checkpoint()?;
    let mut diagnostics = Vec::new();
    let language = info_text(catalog, "/Lang", objects, budget, control, &mut diagnostics)?;
    let info = info_dictionary(bytes, objects, control)?;
    let mut text = |key: &str| -> Result<Option<String>, SafetyError> {
        match info {
            Some(info) => info_text(info, key, objects, budget, control, &mut diagnostics),
            None => Ok(None),
        }
    };
    let mut metadata = Metadata {
        title: text("/Title")?,
        subject: text("/Subject")?,
        authors: text("/Author")?.into_iter().collect(),
        keywords: text("/Keywords")?
            .map(|keywords| {
                keywords
                    .split(',')
                    .map(str::trim)
                    .filter(|keyword| !keyword.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        language,
        description: None,
    };
    if metadata.title.is_none() {
        metadata.title = xmp_title(catalog, objects, budget, control)?;
    }
    Ok((metadata, diagnostics))
}

fn info_dictionary<'a>(
    bytes: &'a [u8],
    objects: &BTreeMap<ObjectId, RawObject<'a>>,
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    let mut info = trailer_entry(bytes, b"/Info", control)?;
    if info.is_none() {
        let mut from = 0usize;
        let mut scanned = 0usize;
        while let Some(relative) = find_subslice_checked(&bytes[from..], b"trailer", control)? {
            from += relative + b"trailer".len();
            if from < scanned {
                continue;
            }
            let (value, end) = dictionary_entry_span(&bytes[from..], b"/Info", control)?;
            info = value.or(info);
            scanned = from + end;
        }
    }
    Ok(info.and_then(|value| match first_reference(value) {
        Some(id) => objects.get(&id).map(|object| object.dict),
        None => Some(value),
    }))
}

fn info_text(
    info: &[u8],
    key: &str,
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Option<String>, SafetyError> {
    let Some(mut value) = dictionary_entry(info, key.as_bytes(), control)? else {
        return Ok(None);
    };
    for _ in 0..MAX_METADATA_REFERENCE_HOPS {
        let Some(object) = first_reference(value).and_then(|id| objects.get(&id)) else {
            break;
        };
        value = object.dict;
    }
    if value.len() > MAX_LITERAL_BYTES {
        return Err(SafetyError::limit(
            "pdf-metadata",
            "literal metadata bytes",
            value.len() as u64,
            MAX_LITERAL_BYTES as u64,
        ));
    }
    budget.text(value.len() as u64)?;
    let decoded = metadata_string_bytes(value).and_then(|raw| decode_text_string(&raw));
    if decoded.is_none() {
        push_diagnostic(
            diagnostics,
            diagnostic(
                None,
                key,
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "This PDF document property could not be decoded and was omitted.",
                PdfReason::DocumentPropertyUndecodable
                    .reason()
                    .with("property", key),
            )?,
        )?;
    }
    Ok(decoded)
}

pub(super) fn annotation_strings(
    value: &[u8],
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<Vec<Vec<u8>>, SafetyError> {
    let control = assembly.control;
    if !value.starts_with(b"[") {
        return Ok(annotation_string(value, assembly)?.into_iter().collect());
    }
    let mut strings = Vec::new();
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    lexer.syntax_token(control)?;
    loop {
        let start = lexer.position;
        if matches!(lexer.syntax_token(control)?, None | Some(b"]")) {
            return Ok(strings);
        }
        lexer.position = start;
        lexer.skip_value(control, 0)?;
        strings.extend(annotation_string(
            value[start..lexer.position].trim_ascii(),
            assembly,
        )?);
    }
}

fn annotation_string(
    value: &[u8],
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<Option<Vec<u8>>, SafetyError> {
    if let Some(bytes) = metadata_string_bytes(value) {
        return Ok(Some(bytes));
    }
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    let control = assembly.control;
    let reference = (|| -> Result<Option<ObjectId>, SafetyError> {
        let number = lexer.syntax_token(control)?.and_then(parse_u32);
        let generation = lexer.syntax_token(control)?.and_then(parse_u16);
        let marker = lexer.syntax_token(control)?;
        Ok(match (number, generation, marker) {
            (Some(number), Some(generation), Some(b"R")) => Some(ObjectId { number, generation }),
            _ => None,
        })
    })()?;
    let Some(id) = reference else {
        return Ok(None);
    };
    let _guard = assembly
        .budget
        .resolve(PdfObjectRef::new(id.number, id.generation))?;
    Ok(assembly
        .objects
        .get(&id)
        .and_then(|object| metadata_string_bytes(object.dict.trim_ascii())))
}

pub(super) fn metadata_string_bytes(value: &[u8]) -> Option<Vec<u8>> {
    match value.first()? {
        b'(' => literal_string_bytes(value.get(1..value.len().checked_sub(1)?)?),
        b'<' => hex_string_bytes(value.get(1..value.len().checked_sub(1)?)?),
        _ => None,
    }
}

fn literal_string_bytes(inner: &[u8]) -> Option<Vec<u8>> {
    let mut raw = Vec::with_capacity(inner.len().min(MAX_PREALLOCATED_BYTES));
    let mut position = 0usize;
    while let Some(byte) = inner.get(position).copied() {
        position += 1;
        if byte != b'\\' {
            raw.push(byte);
            continue;
        }
        let escaped = inner.get(position).copied()?;
        position += 1;
        match escaped {
            b'\n' => {}
            b'\r' => {
                if inner.get(position) == Some(&b'\n') {
                    position += 1;
                }
            }
            b'0'..=b'7' => {
                let mut value = u16::from(escaped - b'0');
                for _ in 0..2 {
                    let Some(digit @ b'0'..=b'7') = inner.get(position).copied() else {
                        break;
                    };
                    value = value * 8 + u16::from(digit - b'0');
                    position += 1;
                }
                raw.push(value as u8);
            }
            b'n' => raw.push(b'\n'),
            b'r' => raw.push(b'\r'),
            b't' => raw.push(b'\t'),
            b'b' => raw.push(0x08),
            b'f' => raw.push(0x0c),
            other => raw.push(other),
        }
    }
    Some(raw)
}

fn hex_string_bytes(inner: &[u8]) -> Option<Vec<u8>> {
    let mut digits = Vec::with_capacity(inner.len().min(MAX_PREALLOCATED_BYTES));
    for byte in inner.iter().filter(|byte| !byte.is_ascii_whitespace()) {
        digits.push((*byte as char).to_digit(16)? as u8);
    }
    Some(
        digits
            .chunks(2)
            .map(|pair| pair[0] << 4 | pair.get(1).copied().unwrap_or(0))
            .collect(),
    )
}

fn decode_text_string(raw: &[u8]) -> Option<String> {
    let (text, repaired) = decode_text_string_lossy(raw);
    (!repaired).then_some(text)
}

pub(super) fn decode_text_string_lossy(raw: &[u8]) -> (String, bool) {
    let mut repaired = false;
    if let Some(utf16) = raw.strip_prefix(&[0xFE, 0xFF]) {
        let units = utf16
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
        let mut text = String::new();
        for unit in char::decode_utf16(units) {
            text.push(unit.unwrap_or_else(|_| {
                repaired = true;
                char::REPLACEMENT_CHARACTER
            }));
        }
        if utf16.len() % 2 != 0 {
            text.push(char::REPLACEMENT_CHARACTER);
            repaired = true;
        }
        return (text, repaired);
    }
    if let Some(utf8) = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        let text = String::from_utf8_lossy(utf8);
        return (text.to_string(), matches!(text, std::borrow::Cow::Owned(_)));
    }
    let text = raw
        .iter()
        .map(|byte| {
            pdf_doc_char(*byte).unwrap_or_else(|| {
                repaired = true;
                char::REPLACEMENT_CHARACTER
            })
        })
        .collect();
    (text, repaired)
}

pub(super) fn pdf_doc_char(byte: u8) -> Option<char> {
    const LOW: [char; 8] = [
        '\u{02D8}', '\u{02C7}', '\u{02C6}', '\u{02D9}', '\u{02DD}', '\u{02DB}', '\u{02DA}',
        '\u{02DC}',
    ];
    const HIGH: [char; 31] = [
        '\u{2022}', '\u{2020}', '\u{2021}', '\u{2026}', '\u{2014}', '\u{2013}', '\u{0192}',
        '\u{2044}', '\u{2039}', '\u{203A}', '\u{2212}', '\u{2030}', '\u{201E}', '\u{201C}',
        '\u{201D}', '\u{2018}', '\u{2019}', '\u{201A}', '\u{2122}', '\u{FB01}', '\u{FB02}',
        '\u{0141}', '\u{0152}', '\u{0160}', '\u{0178}', '\u{017D}', '\u{0131}', '\u{0142}',
        '\u{0153}', '\u{0161}', '\u{017E}',
    ];
    match byte {
        0x18..=0x1F => Some(LOW[usize::from(byte - 0x18)]),
        0x7F | 0x9F | 0xAD => None,
        0x80..=0x9E => Some(HIGH[usize::from(byte - 0x80)]),
        0xA0 => Some('\u{20AC}'),
        other => Some(char::from(other)),
    }
}
