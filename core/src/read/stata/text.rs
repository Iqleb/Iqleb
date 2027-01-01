use crate::read::transcode::WINDOWS_1252_C1;

const MAX_TEXT_BYTES: usize = 3 * super::input::MAX_READ_BYTES as usize;

pub(super) fn decode_text(bytes: &[u8], utf8: bool) -> Option<String> {
    if utf8 {
        return String::from_utf8(bytes.to_vec()).ok();
    }
    let characters = || {
        bytes.iter().map(|&byte| match byte {
            0x80..=0x9f => char::from_u32(u32::from(WINDOWS_1252_C1[usize::from(byte) - 0x80]))
                .filter(|c| *c != '\0'),
            _ => Some(char::from(byte)),
        })
    };
    let len: usize = characters().flatten().map(char::len_utf8).sum();
    let mut text = String::with_capacity(len.min(MAX_TEXT_BYTES));
    for character in characters() {
        text.push(character?);
    }
    Some(text)
}

pub(super) fn decode_field(field: &[u8], utf8: bool) -> Option<String> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    decode_text(&field[..end], utf8)
}

pub(super) fn is_text(bytes: &[u8], utf8: bool) -> bool {
    let defined =
        |byte: &u8| !matches!(byte, 0x80..=0x9f) || WINDOWS_1252_C1[usize::from(*byte) - 0x80] != 0;
    !bytes.contains(&0)
        && if utf8 {
            std::str::from_utf8(bytes).is_ok()
        } else {
            bytes.iter().all(defined)
        }
}
