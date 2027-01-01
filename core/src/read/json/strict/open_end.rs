use crate::JsonOpen;

pub(crate) fn ends_inside_string(bytes: &[u8]) -> bool {
    let (mut inside, mut escaped) = (false, false);
    for &byte in bytes {
        if escaped {
            escaped = false;
        } else if inside {
            match byte {
                b'\\' => escaped = true,
                b'"' => inside = false,
                _ => {}
            }
        } else if byte == b'"' {
            inside = true;
        }
    }
    inside
}

pub(crate) fn open_at_end(bytes: &[u8], in_string: bool) -> Option<JsonOpen> {
    let tail = bytes.trim_ascii_end();
    let word = tail
        .iter()
        .rposition(|b| !(b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-')))
        .map_or(tail, |at| &tail[at + 1..]);
    if in_string {
        Some(JsonOpen::String)
    } else if tail.last() == Some(&b':') {
        Some(JsonOpen::AfterColon)
    } else if [&b"true"[..], b"false", b"null"]
        .iter()
        .any(|w| w.starts_with(word) && w.len() > word.len() && !word.is_empty())
    {
        Some(JsonOpen::Word)
    } else if matches!(word.first(), Some(b'0'..=b'9' | b'-'))
        && !word.last().is_some_and(u8::is_ascii_digit)
    {
        Some(JsonOpen::Number)
    } else {
        None
    }
}
