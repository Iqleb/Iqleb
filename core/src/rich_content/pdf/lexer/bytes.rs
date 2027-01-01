use super::*;

pub(in crate::rich_content::pdf) fn find_subslice(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes
        .windows(needle.len())
        .position(|window| window == needle)
}

pub(in crate::rich_content::pdf) fn find_subslice_checked(
    bytes: &[u8],
    needle: &[u8],
    control: &WorkControl,
) -> Result<Option<usize>, SafetyError> {
    if bytes.len() < needle.len() {
        return Ok(None);
    }
    for (index, candidate) in bytes.windows(needle.len()).enumerate() {
        if index.is_multiple_of(64 * 1024) {
            control.checkpoint()?;
        }
        #[cfg(test)]
        SCAN_STEPS.set(SCAN_STEPS.get() + 1);
        if candidate == needle {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

pub(super) fn next_pdf_line(
    bytes: &[u8],
    start: usize,
    control: &WorkControl,
) -> Result<Option<(usize, usize)>, SafetyError> {
    if start >= bytes.len() {
        return Ok(None);
    }
    let mut end = start;
    while end < bytes.len() && !matches!(bytes[end], b'\n' | b'\r') {
        if (end - start).is_multiple_of(64 * 1024) {
            control.checkpoint()?;
        }
        end += 1;
    }
    let mut next = end;
    if bytes.get(next) == Some(&b'\r') {
        next += 1;
    }
    if bytes.get(next) == Some(&b'\n') {
        next += 1;
    }
    Ok(Some((end, next)))
}

pub(in crate::rich_content::pdf) fn find_line_marker(
    bytes: &[u8],
    marker: &[u8],
    control: &WorkControl,
) -> Result<Option<usize>, SafetyError> {
    let mut line_start = 0usize;
    while let Some((line_end, next_line)) = next_pdf_line(bytes, line_start, control)? {
        if trim_pdf_whitespace(&bytes[line_start..line_end])
            .strip_prefix(marker)
            .is_some_and(|rest| rest.first().is_none_or(|byte| is_pdf_delimiter(*byte)))
        {
            return Ok(Some(line_start));
        }
        line_start = next_line;
    }
    Ok(None)
}

pub(in crate::rich_content::pdf) fn trim_pdf_whitespace(bytes: &[u8]) -> &[u8] {
    bytes.trim_ascii()
}

pub(in crate::rich_content::pdf) fn trim_pdf_line_end(bytes: &[u8]) -> &[u8] {
    bytes
        .strip_suffix(b"\r\n")
        .or_else(|| bytes.strip_suffix(b"\n"))
        .or_else(|| bytes.strip_suffix(b"\r"))
        .unwrap_or(bytes)
}

pub(in crate::rich_content::pdf) fn is_pdf_delimiter(byte: u8) -> bool {
    byte.is_ascii_whitespace()
        || byte == 0
        || matches!(byte, b'/' | b'<' | b'>' | b'[' | b']' | b'(' | b')' | b'%')
}

pub(in crate::rich_content::pdf) fn parse_u32(bytes: &[u8]) -> Option<u32> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

pub(in crate::rich_content::pdf) fn parse_u16(bytes: &[u8]) -> Option<u16> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}
