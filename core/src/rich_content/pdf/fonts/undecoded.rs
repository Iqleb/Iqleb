use super::*;

pub(in crate::rich_content::pdf) fn reject_undecoded_fonts(
    used: &BTreeSet<String>,
    resources: Option<&[u8]>,
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    cache: &FontEntryCache,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let Some(fonts) = resource_category(resources, b"/Font", objects, control)? else {
        return Ok(());
    };
    let entries = cache.get(fonts, budget, || font_entries(fonts, control))?;
    for name in used {
        control.checkpoint()?;
        let Some(&(start, end)) = entries.get(name.as_str()) else {
            continue;
        };
        let entry = &fonts[start..end];
        let font = if entry.starts_with(b"<<") {
            entry
        } else {
            match first_reference(entry).and_then(|id| objects.get(&id)) {
                Some(object) => object.dict,
                None => continue,
            }
        };
        if let Some(base) = undecoded_font(font, name, objects, control)? {
            return Err(undecoded_error(&base, font, objects, control)?);
        }
    }
    Ok(())
}

pub(super) fn base_font(font: &[u8], control: &WorkControl) -> Result<Option<String>, SafetyError> {
    let base = dictionary_entry(font, b"/BaseFont", control)?
        .and_then(|value| value.strip_prefix(b"/"))
        .map(|value| String::from_utf8_lossy(value).into_owned());
    Ok(base.map(|value| {
        let bytes = value.as_bytes();
        if bytes.len() > 7 && bytes[6] == b'+' && bytes[..6].iter().all(u8::is_ascii_uppercase) {
            value[7..].to_owned()
        } else {
            value
        }
    }))
}

pub(super) fn symbolic_family(base: Option<&str>) -> Option<&'static SymbolTable> {
    match base.and_then(|value| value.split([',', '-']).next()) {
        Some("Symbol") => Some(&SYMBOL_CHARACTERS),
        Some("ZapfDingbats") => Some(&ZAPF_DINGBATS_CHARACTERS),
        _ => None,
    }
}

pub(super) fn has_custom_encoding(font: &[u8], control: &WorkControl) -> Result<bool, SafetyError> {
    Ok(
        dictionary_entry(font, b"/Subtype", control)? == Some(b"/Type0")
            || dictionary_entry(font, b"/ToUnicode", control)?.is_some()
            || dictionary_entry(font, b"/Encoding", control)?.is_some(),
    )
}

pub(super) fn undecoded_font(
    font: &[u8],
    resource_name: &str,
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    control: &WorkControl,
) -> Result<Option<String>, SafetyError> {
    let base = base_font(font, control)?;
    let undecoded = if dictionary_entry(font, b"/Subtype", control)? == Some(b"/Type0") {
        composite_cause(font, objects, control)?.is_some()
    } else if dictionary_entry(font, b"/ToUnicode", control)?.is_some() {
        false
    } else if symbolic_family(base.as_deref()).is_some() {
        has_custom_encoding(font, control)?
    } else {
        match dictionary_entry(font, b"/Encoding", control)? {
            Some(encoding) => !encoding_decoded(encoding, objects, control)?,
            None => false,
        }
    };
    Ok(undecoded.then(|| base.unwrap_or_else(|| resource_name.to_owned())))
}

pub(super) fn encoding_decoded(
    encoding: &[u8],
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    control: &WorkControl,
) -> Result<bool, SafetyError> {
    let Some(encoding) = resolve_encoding(encoding, objects) else {
        return Ok(false);
    };
    if encoding.starts_with(b"<<") {
        if dictionary_entry(encoding, b"/Differences", control)?.is_some() {
            return Ok(false);
        }
        return Ok(dictionary_entry(encoding, b"/BaseEncoding", control)?
            .is_none_or(standard_latin_encoding));
    }
    Ok(standard_latin_encoding(encoding))
}

pub(super) fn standard_latin_encoding(name: &[u8]) -> bool {
    LatinEncoding::from_name(name).is_some()
}

pub(super) fn undecoded_error(
    base: &str,
    font: &[u8],
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    control: &WorkControl,
) -> Result<SafetyError, SafetyError> {
    let cause = if dictionary_entry(font, b"/Subtype", control)? == Some(b"/Type0") {
        composite_cause(font, objects, control)?
            .unwrap_or_else(|| "a Type0 composite font".to_owned())
    } else {
        match dictionary_entry(font, b"/Encoding", control)? {
            None => "its built-in symbolic encoding".to_owned(),
            Some(entry) => match resolve_encoding(entry, objects) {
                Some(encoding) if encoding.starts_with(b"<<") => {
                    if dictionary_entry(encoding, b"/Differences", control)?.is_some() {
                        "a /Differences array".to_owned()
                    } else {
                        "a custom /Encoding dictionary".to_owned()
                    }
                }
                Some(name) => format!("/Encoding {}", String::from_utf8_lossy(name)),
                None => "an unreadable /Encoding".to_owned(),
            },
        }
    };
    Ok(unsupported(format!(
        "PDF text in font {base} uses an encoding Iqleb does not decode ({cause})"
    )))
}

pub(super) fn resolve_encoding<'a>(
    encoding: &'a [u8],
    objects: &'a BTreeMap<ObjectId, RawObject<'_>>,
) -> Option<&'a [u8]> {
    if encoding.starts_with(b"/") || encoding.starts_with(b"<<") {
        return Some(encoding);
    }
    first_reference(encoding)
        .and_then(|id| objects.get(&id))
        .map(|object| object.dict)
}

pub(super) fn no_encoding_message(font: &str) -> String {
    format!(
        "PDF text in font {font} uses bytes above 0x7F and the font declares no /Encoding that Iqleb can read, so it cannot tell how to read them"
    )
}

pub(super) fn descendant_font<'a>(
    font: &'a [u8],
    objects: &'a BTreeMap<ObjectId, RawObject<'_>>,
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    let Some(entry) = dictionary_entry(font, b"/DescendantFonts", control)? else {
        return Ok(None);
    };
    let array = if entry.starts_with(b"[") {
        entry
    } else {
        match first_reference(entry).and_then(|id| objects.get(&id)) {
            Some(object) => object.dict,
            None => return Ok(None),
        }
    };
    let mut lexer = Lexer {
        bytes: array,
        position: 0,
    };
    if lexer.syntax_token(control)? != Some(b"[") {
        return Ok(None);
    }
    lexer.skip_whitespace_and_comments(control)?;
    let start = lexer.position;
    if lexer.syntax_token(control)? == Some(b"]") {
        return Ok(None);
    }
    lexer.position = start;
    lexer.skip_value(control, 0)?;
    let element = &array[start..lexer.position];
    if lexer.syntax_token(control)? != Some(b"]") {
        return Ok(None);
    }
    if element.starts_with(b"<<") {
        return Ok(Some(element));
    }
    Ok(first_reference(element)
        .and_then(|id| objects.get(&id))
        .map(|object| object.dict))
}

pub(super) fn composite_cause(
    font: &[u8],
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    control: &WorkControl,
) -> Result<Option<String>, SafetyError> {
    let prefix = "a Type0 composite font";
    match dictionary_entry(font, b"/Encoding", control)? {
        Some(b"/Identity-H") => {}
        Some(name) if name.starts_with(b"/") => {
            let shown = String::from_utf8_lossy(name)
                .chars()
                .take(64)
                .collect::<String>();
            return Ok(Some(if name.ends_with(b"-V") {
                format!("{prefix} in vertical writing mode (/Encoding {shown})")
            } else {
                format!("{prefix} with /Encoding {shown}")
            }));
        }
        Some(_) => {
            return Ok(Some(format!(
                "{prefix} with an embedded CMap as its /Encoding"
            )))
        }
        None => return Ok(Some(format!("{prefix} with no /Encoding"))),
    }
    if dictionary_entry(font, b"/ToUnicode", control)?.is_none() {
        return Ok(Some(format!(
            "{prefix} with no /ToUnicode map, whose glyphs Iqleb cannot name"
        )));
    }
    let subtype = match descendant_font(font, objects, control)? {
        Some(descendant) => dictionary_entry(descendant, b"/Subtype", control)?,
        None => None,
    };
    Ok(match subtype {
        Some(b"/CIDFontType0" | b"/CIDFontType2") => None,
        _ => Some(format!(
            "{prefix} whose single descendant is not a CIDFontType0 or CIDFontType2 font"
        )),
    })
}
