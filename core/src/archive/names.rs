use super::entry::EntryKind;
use super::error::NameProblem;

const RESERVED_STEMS: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
const RESERVED_NUMBERED: [&str; 2] = ["COM", "LPT"];
const RESERVED_BYTES: &[u8] = b"<>:\"|?*";

pub fn check_name(name: &[u8], max_bytes: usize) -> Result<(), NameProblem> {
    if name.is_empty() {
        return Err(NameProblem::Empty);
    }
    if name.len() > max_bytes {
        return Err(NameProblem::TooLong {
            bytes: name.len(),
            limit: max_bytes,
        });
    }
    if name.contains(&0) {
        return Err(NameProblem::Nul);
    }
    if matches!(name[0], b'/' | b'\\') {
        return Err(NameProblem::Absolute);
    }
    if name.len() >= 2 && name[0].is_ascii_alphabetic() && name[1] == b':' {
        return Err(NameProblem::DriveLetter);
    }
    if components(name).any(|component| component.trim_ascii_end() == b"..") {
        return Err(NameProblem::ParentComponent);
    }
    Ok(())
}

pub fn is_windows_reserved(name: &[u8]) -> bool {
    components(name).any(reserved_component)
}

pub(super) fn normalized(name: &[u8], backslash_separators: bool) -> Vec<u8> {
    if !backslash_separators {
        return name.to_vec();
    }
    name.iter()
        .map(|byte| if *byte == b'\\' { b'/' } else { *byte })
        .collect()
}

pub(super) fn with_clear_separators(name: &[u8]) -> Vec<u8> {
    let code_page = std::str::from_utf8(name).is_err();
    let (mut after_lead, mut after_japanese_lead) = (false, false);
    name.iter()
        .map(|byte| {
            let second_half = code_page && (after_lead || after_japanese_lead);
            after_lead = !after_lead && matches!(byte, 0x81..=0xfe);
            after_japanese_lead = !after_japanese_lead && matches!(byte, 0x81..=0x9f | 0xe0..=0xfc);
            if *byte == b'\\' && !second_half {
                b'/'
            } else {
                *byte
            }
        })
        .collect()
}

pub(super) fn key(name: &[u8]) -> Vec<u8> {
    name.split(|byte| *byte == b'/')
        .filter(|component| !component.is_empty() && *component != b".")
        .collect::<Vec<_>>()
        .join(&b'/')
}

pub(super) fn folded(key: &[u8]) -> Vec<u8> {
    match std::str::from_utf8(key) {
        Ok(text) => text.to_lowercase().into_bytes(),
        Err(_) => key.to_ascii_lowercase(),
    }
}

pub(super) fn top_level(name: &[u8]) -> (Vec<u8>, bool) {
    let key = key(name);
    match key.iter().position(|byte| *byte == b'/') {
        Some(end) => (key[..end].to_vec(), true),
        None => (key, false),
    }
}

pub(super) fn is_mac_metadata(name: &[u8], kind: &EntryKind) -> bool {
    let in_macosx = top_level(name).0 == b"__MACOSX";
    match kind {
        EntryKind::Directory => in_macosx,
        EntryKind::File => base_name(name) == b".DS_Store" || in_macosx && is_apple_double(name),
        _ => false,
    }
}

pub(super) fn is_apple_double(name: &[u8]) -> bool {
    base_name(name).starts_with(b"._")
}

fn base_name(name: &[u8]) -> &[u8] {
    components(name).next_back().unwrap_or_default()
}

pub(crate) fn shown(name: &[u8]) -> String {
    const MAX_SHOWN_CHARS: usize = 120;
    let text = String::from_utf8_lossy(name);
    let mut shown: String = text.escape_debug().take(MAX_SHOWN_CHARS).collect();
    if text.escape_debug().nth(MAX_SHOWN_CHARS).is_some() {
        shown.push('…');
    }
    shown
}

fn components(name: &[u8]) -> impl DoubleEndedIterator<Item = &[u8]> {
    name.split(|byte| matches!(byte, b'/' | b'\\'))
        .filter(|component| !component.is_empty())
}

fn reserved_component(component: &[u8]) -> bool {
    if component.ends_with(b".") || component.ends_with(b" ") {
        return component != b"." && component != b"..";
    }
    if component
        .iter()
        .any(|byte| *byte < 0x20 || RESERVED_BYTES.contains(byte))
    {
        return true;
    }
    let stem = component
        .split(|byte| *byte == b'.')
        .next()
        .unwrap_or_default()
        .trim_ascii_end()
        .to_ascii_uppercase();
    RESERVED_STEMS
        .iter()
        .any(|reserved| stem == reserved.as_bytes())
        || RESERVED_NUMBERED.iter().any(|prefix| {
            stem.strip_prefix(prefix.as_bytes())
                .is_some_and(|digit| matches!(digit, [b'1'..=b'9'] | [0xC2, 0xB9 | 0xB2 | 0xB3]))
        })
}
