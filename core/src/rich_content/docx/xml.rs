use super::*;

pub(super) fn attributes(
    element: &BytesStart<'_>,
) -> Result<BTreeMap<String, String>, SafetyError> {
    let mut output = BTreeMap::new();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| {
            SafetyError::new(SafetyCode::Malformed, "docx-xml", "an attribute is damaged")
        })?;
        let key = local_name(attribute.key.as_ref());
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|_| {
                SafetyError::new(
                    SafetyCode::Malformed,
                    "docx-xml",
                    "an attribute value is damaged",
                )
            })?
            .into_owned();
        output.insert(key.to_owned(), value);
    }
    Ok(output)
}

pub(super) fn read_text(
    reader: &mut Reader<Cursor<&[u8]>>,
    end: &str,
) -> Result<String, SafetyError> {
    let mut output = String::new();
    let mut buffer = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer).map_err(xml_error)? {
            Event::Text(text) => output.push_str(&text),
            Event::CData(text) => output.push_str(&text),
            Event::GeneralRef(reference) => {
                let name: &str = reference.as_ref();
                match quick_xml::escape::resolve_xml_entity(name) {
                    Some(text) => output.push_str(text),
                    None if reference.is_char_ref() => {
                        let character = reference
                            .resolve_char_ref()
                            .map_err(|_| {
                                SafetyError::new(
                                    SafetyCode::Malformed,
                                    "docx-xml",
                                    "a character reference is damaged",
                                )
                            })?
                            .ok_or_else(|| {
                                SafetyError::new(
                                    SafetyCode::Malformed,
                                    "docx-xml",
                                    "empty numeric character reference",
                                )
                            })?;
                        output.push(character);
                    }
                    None => {
                        return Err(SafetyError::new(
                            SafetyCode::UnsupportedFeature,
                            "docx-xml",
                            "custom entity reference is refused",
                        ))
                    }
                }
            }
            Event::End(element) if named(element.name().as_ref(), end) => break,
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            Event::Eof => return Err(unclosed("word/document.xml", end)),
            _ => {}
        }
        buffer.clear();
    }
    Ok(output)
}

pub(super) fn next_event<'b>(
    reader: &mut Reader<Cursor<&[u8]>>,
    buffer: &'b mut Vec<u8>,
) -> Result<Event<'b>, quick_xml::Error> {
    match reader.read_event_into(buffer)? {
        Event::Start(element) => {
            let cursor = reader.get_ref();
            let rest = &cursor.get_ref()[cursor.position() as usize..];
            let name = element.name();
            let name = name.as_ref();
            let closed = rest.strip_prefix(b"</").is_some_and(|tail| {
                tail.strip_prefix(name.as_bytes())
                    .is_some_and(|tail| tail.trim_ascii_start().starts_with(b">"))
            });
            if closed {
                reader.read_event_into(&mut Vec::new())?;
                Ok(Event::Empty(element))
            } else {
                Ok(Event::Start(element))
            }
        }
        event => Ok(event),
    }
}

pub(super) fn skip_element(
    reader: &mut Reader<Cursor<&[u8]>>,
    name: &str,
) -> Result<(), SafetyError> {
    let expected = name.to_owned();
    let mut depth = 1usize;
    let mut buffer = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer).map_err(xml_error)? {
            Event::Start(_) => depth += 1,
            Event::End(element) => {
                depth = depth.checked_sub(1).ok_or_else(|| {
                    unclosed(
                        "word/document.xml",
                        &format!(
                            "element {} while skipping {}",
                            element.name().as_ref(),
                            expected
                        ),
                    )
                })?;
                if depth == 0 && local_name(element.name().as_ref()) == local_name(&expected) {
                    return Ok(());
                }
            }
            Event::Eof => {
                return Err(unclosed(
                    "word/document.xml",
                    &format!("element {expected}"),
                ))
            }
            _ => {}
        }
        buffer.clear();
    }
}

pub(super) fn xml_error(error: quick_xml::Error) -> SafetyError {
    SafetyError::new(SafetyCode::Malformed, "docx-xml", error.to_string())
}

pub(super) fn unclosed(part: &str, construct: &str) -> SafetyError {
    SafetyError::new(
        SafetyCode::Malformed,
        "docx-xml",
        format!("{part}: unclosed {construct}"),
    )
}

pub(super) fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

pub(super) fn named(name: &str, expected: &str) -> bool {
    local_name(name) == expected
}

pub(super) fn enabled(attributes: &BTreeMap<String, String>) -> bool {
    !matches!(
        attributes.get("val").map(String::as_str),
        Some("0" | "false" | "off" | "none")
    )
}

pub(super) fn nonempty(value: String) -> Option<String> {
    (!value.is_empty()).then_some(value)
}

pub(super) fn outline_heading(attributes: &BTreeMap<String, String>) -> Option<HeadingLevel> {
    match attributes.get("val")?.parse::<u8>().ok()? {
        0 => Some(HeadingLevel::Level1),
        1 => Some(HeadingLevel::Level2),
        2 => Some(HeadingLevel::Level3),
        3 => Some(HeadingLevel::Level4),
        4 => Some(HeadingLevel::Level5),
        5 => Some(HeadingLevel::Level6),
        _ => None,
    }
}

pub(super) fn heading_level(value: &str) -> Option<HeadingLevel> {
    match value.to_ascii_lowercase().replace(' ', "").as_str() {
        "heading1" => Some(HeadingLevel::Level1),
        "heading2" => Some(HeadingLevel::Level2),
        "heading3" => Some(HeadingLevel::Level3),
        "heading4" => Some(HeadingLevel::Level4),
        "heading5" => Some(HeadingLevel::Level5),
        "heading6" => Some(HeadingLevel::Level6),
        _ => None,
    }
}

pub(super) fn parse_rgb(value: &str) -> Option<RgbColor> {
    let value = value.strip_prefix('#').unwrap_or(value);
    if value.len() != 6 || !value.is_ascii() {
        return None;
    }
    Some(RgbColor {
        red: u8::from_str_radix(&value[0..2], 16).ok()?,
        green: u8::from_str_radix(&value[2..4], 16).ok()?,
        blue: u8::from_str_radix(&value[4..6], 16).ok()?,
    })
}

pub(super) fn is_unsupported_paragraph_element(name: &str) -> bool {
    matches!(
        local_name(name),
        "del" | "commentRangeStart" | "commentRangeEnd" | "footnoteReference" | "endnoteReference"
    )
}

pub(super) fn is_unsupported_run_element(name: &str) -> bool {
    matches!(
        local_name(name),
        "object" | "pict" | "fldChar" | "instrText" | "commentReference"
    )
}

pub(super) fn is_content_free_marker(name: &str) -> bool {
    matches!(
        local_name(name),
        "bookmarkStart"
            | "bookmarkEnd"
            | "footnoteRef"
            | "endnoteRef"
            | "lastRenderedPageBreak"
            | "proofErr"
            | "softHyphen"
            | "sdtPr"
            | "sdtEndPr"
            | "smartTagPr"
            | "customXmlPr"
            | "tblPr"
            | "tblGrid"
            | "trPr"
            | "tblPrEx"
            | "tcPr"
            | "moveFromRangeStart"
            | "moveFromRangeEnd"
            | "moveToRangeStart"
            | "moveToRangeEnd"
    )
}

pub(super) fn is_transparent(name: &str) -> bool {
    matches!(
        local_name(name),
        "ins"
            | "moveTo"
            | "smartTag"
            | "customXml"
            | "fldSimple"
            | "sdt"
            | "sdtContent"
            | "bdo"
            | "dir"
    )
}
