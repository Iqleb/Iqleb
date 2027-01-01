use super::*;

pub(in crate::rich_content::pdf) fn find_catalog<'a>(
    bytes: &[u8],
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    control: &WorkControl,
) -> Result<&'a RawObject<'a>, SafetyError> {
    if let Some(root) = trailer_entry(bytes, b"/Root", control)?
        .and_then(first_reference)
        .and_then(|id| objects.get(&id))
    {
        if root.kind == Some(b"/Catalog")
            || (root.kind.is_none() && dictionary_has_key(root.dict, b"Pages", control)?)
        {
            return Ok(root);
        }
    }
    objects
        .values()
        .rev()
        .find(|object| object.kind == Some(b"/Catalog"))
        .ok_or_else(|| malformed("PDF catalog is missing"))
}

pub(in crate::rich_content::pdf) fn trailer_entry<'a>(
    bytes: &'a [u8],
    key: &[u8],
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    let tail = &bytes[bytes.len().saturating_sub(STARTXREF_TAIL)..];
    let Some(marker) = tail
        .windows(b"startxref".len())
        .rposition(|window| window == b"startxref")
    else {
        return Ok(None);
    };
    let mut position = parse_offset(&tail[marker + b"startxref".len()..]);
    let mut visited = BTreeSet::new();
    for _ in 0..MAX_TRAILER_HOPS {
        let Some(offset) = position.filter(|offset| visited.insert(*offset)) else {
            break;
        };
        control.checkpoint()?;
        let Some(dict) = bytes.get(offset..).and_then(trailer_dictionary) else {
            break;
        };
        if let Some(value) = dictionary_entry(dict, key, control)? {
            return Ok(Some(value));
        }
        position = dictionary_entry(dict, b"/Prev", control)?.and_then(parse_offset);
    }
    Ok(None)
}

pub(super) fn take_number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let bytes = bytes.trim_ascii_start();
    let end = bytes
        .iter()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(bytes.len());
    let number = std::str::from_utf8(&bytes[..end]).ok()?.parse().ok()?;
    Some((number, &bytes[end..]))
}

pub(super) fn parse_offset(bytes: &[u8]) -> Option<usize> {
    take_number(bytes).map(|(number, _)| number)
}

pub(super) fn trailer_dictionary(section: &[u8]) -> Option<&[u8]> {
    let Some(mut rest) = section.strip_prefix(b"xref") else {
        let (_, rest) = take_number(section)?;
        let (_, rest) = take_number(rest)?;
        return rest.trim_ascii_start().strip_prefix(b"obj");
    };
    for _ in 0..MAX_XREF_SUBSECTIONS {
        rest = rest.trim_ascii_start();
        if let Some(trailer) = rest.strip_prefix(b"trailer") {
            return Some(trailer);
        }
        let (_, after_start) = take_number(rest)?;
        let (count, entries) = take_number(after_start)?;
        rest = entries.trim_ascii_start().get(count.checked_mul(20)?..)?;
    }
    None
}
