use super::entry_cache::{cached_entry, remember_entry};
use super::*;

pub(super) fn name_matches(name: &[u8], key: &[u8]) -> bool {
    name == key || (name.contains(&b'#') && decoded_name(name).is_ok_and(|decoded| decoded == key))
}

pub(in crate::rich_content::pdf) fn dictionary_has_key(
    bytes: &[u8],
    key: &[u8],
    control: &WorkControl,
) -> Result<bool, SafetyError> {
    dictionary_key_span(bytes, key, control).map(|(found, _)| found)
}

pub(in crate::rich_content::pdf) fn dictionary_key_span(
    bytes: &[u8],
    key: &[u8],
    control: &WorkControl,
) -> Result<(bool, usize), SafetyError> {
    let mut lexer = Lexer { bytes, position: 0 };
    if lexer.syntax_token(control)? != Some(b"<<") {
        return Ok((false, lexer.position));
    }
    while let Some(name) = lexer.syntax_token(control)?.filter(|name| *name != b">>") {
        if let Some(name) = name.strip_prefix(b"/") {
            if decoded_name(name)? == key {
                return Ok((true, lexer.position));
            }
        }
        lexer.skip_value(control, 0)?;
    }
    Ok((false, lexer.position))
}

pub(in crate::rich_content::pdf) fn object_ref_after(bytes: &[u8], key: &[u8]) -> Option<ObjectId> {
    let position = find_subslice(bytes, key)? + key.len();
    first_reference(&bytes[position..])
}

pub(in crate::rich_content::pdf) fn dictionary_value<'a>(
    bytes: &'a [u8],
    key: &[u8],
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    let mut lexer = Lexer { bytes, position: 0 };
    if lexer.syntax_token(control)? != Some(b"<<") {
        return Err(unsupported_content("expected a direct PDF dictionary"));
    }
    let mut value = None;
    loop {
        let name = lexer
            .syntax_token(control)?
            .ok_or_else(|| damaged_dictionary("a dictionary is not closed"))?;
        if name == b">>" {
            return Ok(value);
        }
        if !name.starts_with(b"/") || name.contains(&b'#') {
            return Err(unsupported_content("unsupported PDF dictionary key"));
        }
        let start = lexer.position;
        lexer.skip_value(control, 0)?;
        if name == key {
            if value.is_some() {
                return Err(damaged_dictionary("a dictionary key appears twice"));
            }
            value = Some(&bytes[start..lexer.position]);
        }
    }
}

pub(in crate::rich_content::pdf) fn dictionary_entry<'a>(
    bytes: &'a [u8],
    key: &[u8],
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    if let Some(found) = cached_entry(bytes, key) {
        return Ok(found);
    }
    let (found, _) = dictionary_entry_span(bytes, key, control)?;
    remember_entry(bytes, key, found);
    Ok(found)
}

pub(in crate::rich_content::pdf) fn dictionary_entry_span<'a>(
    bytes: &'a [u8],
    key: &[u8],
    control: &WorkControl,
) -> Result<(Option<&'a [u8]>, usize), SafetyError> {
    let mut lexer = Lexer { bytes, position: 0 };
    if lexer.syntax_token(control)? != Some(b"<<") {
        return Ok((None, lexer.position));
    }
    while let Some(name) = lexer.syntax_token(control)?.filter(|name| *name != b">>") {
        lexer.skip_whitespace_and_comments(control)?;
        let start = lexer.position;
        lexer.skip_value(control, 0)?;
        if name_matches(name, key) {
            return Ok((Some(&bytes[start..lexer.position]), lexer.position));
        }
    }
    Ok((None, lexer.position))
}

pub(in crate::rich_content::pdf) fn dictionary_integer(
    bytes: &[u8],
    key: &[u8],
    control: &WorkControl,
) -> Result<Option<i64>, SafetyError> {
    dictionary_entry(bytes, key, control)?
        .map(integer_value)
        .transpose()
}

pub(in crate::rich_content::pdf) fn integer_value(value: &[u8]) -> Result<i64, SafetyError> {
    std::str::from_utf8(value)
        .ok()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| {
            unsupported("indirect or non-integer PDF numbers are outside the bounded PDF-1 subset")
        })
}

pub(in crate::rich_content::pdf) fn direct_references_in_array_after(
    bytes: &[u8],
    key: &[u8],
) -> Result<Vec<ObjectId>, SafetyError> {
    let start = find_subslice(bytes, key)
        .map(|position| position + key.len())
        .ok_or_else(|| malformed("required PDF reference array is missing"))?;
    references_in_array(&bytes[start..])
}

pub(in crate::rich_content::pdf) fn references_in_array(
    bytes: &[u8],
) -> Result<Vec<ObjectId>, SafetyError> {
    let open = bytes
        .iter()
        .position(|byte| *byte == b'[')
        .map(|position| position + 1)
        .ok_or_else(|| malformed("PDF reference array has no opening bracket"))?;
    let close = bytes[open..]
        .iter()
        .position(|byte| *byte == b']')
        .map(|position| open + position)
        .ok_or_else(|| malformed("PDF reference array has no closing bracket"))?;
    let array = std::str::from_utf8(&bytes[open..close])
        .map_err(|_| unsupported("non-UTF-8 direct PDF reference array"))?;
    let mut words = array.split_ascii_whitespace();
    let mut references = Vec::new();
    while let Some(number) = words.next() {
        let generation = words
            .next()
            .ok_or_else(|| malformed("direct PDF reference is missing generation"))?;
        let marker = words
            .next()
            .ok_or_else(|| malformed("direct PDF reference is missing R marker"))?;
        if marker != "R" {
            return Err(malformed(
                "PDF reference array contains a non-reference value",
            ));
        }
        let number = number
            .parse::<u32>()
            .map_err(|_| malformed("invalid direct PDF object number"))?;
        let generation = generation
            .parse::<u16>()
            .map_err(|_| malformed("invalid direct PDF object generation"))?;
        references.push(ObjectId { number, generation });
    }
    Ok(references)
}

pub(in crate::rich_content::pdf) fn first_reference(bytes: &[u8]) -> Option<ObjectId> {
    let mut position = 0usize;
    while position < bytes.len() {
        while bytes
            .get(position)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            position += 1;
        }
        let number_start = position;
        while bytes
            .get(position)
            .is_some_and(|byte| byte.is_ascii_digit())
        {
            position += 1;
        }
        let number = parse_u32(&bytes[number_start..position])?;
        while bytes
            .get(position)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            position += 1;
        }
        let generation_start = position;
        while bytes
            .get(position)
            .is_some_and(|byte| byte.is_ascii_digit())
        {
            position += 1;
        }
        let generation = parse_u16(&bytes[generation_start..position])?;
        while bytes
            .get(position)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            position += 1;
        }
        if bytes.get(position) == Some(&b'R') {
            return Some(ObjectId { number, generation });
        }
        position = position.saturating_add(1);
    }
    None
}

pub(in crate::rich_content::pdf) fn dictionary_after(bytes: &[u8]) -> Option<&[u8]> {
    let start = find_subslice(bytes, b"<<")?;
    let mut depth = 0usize;
    let mut position = start;
    while position + 1 < bytes.len() {
        match &bytes[position..position + 2] {
            b"<<" => {
                depth += 1;
                position += 2;
            }
            b">>" => {
                depth = depth.checked_sub(1)?;
                position += 2;
                if depth == 0 {
                    return Some(&bytes[start + 2..position - 2]);
                }
            }
            _ => position += 1,
        }
    }
    None
}
