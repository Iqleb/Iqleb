use super::arabic_fold::FOLDS;
use super::*;

const MAX_DESTINATION_HEX_DIGITS: usize = 64;
const MAX_CODE_HEX_DIGITS: usize = 16;
const MAX_ASSIGNMENTS: u64 = 1 << 20;
const SLOT_BYTES: u64 = 96;
const MAX_SLOTS: usize = 1 << 16;

pub(super) struct ToUnicode {
    width: usize,
    codes: Vec<Option<Box<str>>>,
    assignments: u64,
    _charge: PdfRetainGuard,
}

impl ToUnicode {
    pub(super) fn width(&self) -> usize {
        self.width
    }

    pub(super) fn get(&self, code: u16) -> Option<&str> {
        self.codes.get(usize::from(code))?.as_deref()
    }

    fn assign(&mut self, code: u16, text: String) -> Result<(), SafetyError> {
        self.assignments += 1;
        if self.assignments > MAX_ASSIGNMENTS {
            return Err(SafetyError::limit(
                "pdf-tounicode",
                "map assignments",
                self.assignments,
                MAX_ASSIGNMENTS,
            ));
        }
        self.codes[usize::from(code)] = Some(text.into_boxed_str());
        Ok(())
    }

    fn mismatch(&self) -> &'static str {
        match self.width {
            1 => "codes longer than one byte",
            _ => "codes that are not two bytes long",
        }
    }
}

pub(super) fn read_to_unicode(
    bytes: &[u8],
    width: usize,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Result<ToUnicode, &'static str>, SafetyError> {
    let mut codes = Vec::new();
    codes.resize((1usize << (8 * width)).min(MAX_SLOTS), None);
    let charge = budget.retain_scoped(codes.len() as u64 * SLOT_BYTES)?;
    let mut map = ToUnicode {
        width,
        codes,
        assignments: 0,
        _charge: charge,
    };
    let mut lexer = Lexer { bytes, position: 0 };
    loop {
        let token = match lexer.syntax_token(control) {
            Ok(Some(token)) => token,
            Ok(None) => return Ok(Ok(map)),
            Err(error) if tolerated_content_error(&error) => {
                return Ok(Err("an unterminated string"))
            }
            Err(error) => return Err(error),
        };
        let section = match token {
            b"beginbfchar" => Section::Char,
            b"beginbfrange" => Section::Range,
            b"begincodespacerange" => Section::Space,
            b"usecmap" => return Ok(Err("a usecmap reference to another CMap")),
            _ => continue,
        };
        if let Err(reason) = read_section(&mut lexer, section, &mut map, control)? {
            return Ok(Err(reason));
        }
    }
}

#[derive(Clone, Copy)]
enum Section {
    Char,
    Range,
    Space,
}

impl Section {
    fn end(self) -> &'static [u8] {
        match self {
            Self::Char => b"endbfchar",
            Self::Range => b"endbfrange",
            Self::Space => b"endcodespacerange",
        }
    }
}

fn read_section(
    lexer: &mut Lexer<'_>,
    section: Section,
    map: &mut ToUnicode,
    control: &WorkControl,
) -> Result<Result<(), &'static str>, SafetyError> {
    loop {
        let Some(first) = next_token(lexer, control)? else {
            return Ok(Err("a section that never ends"));
        };
        if first == section.end() {
            return Ok(Ok(()));
        }
        let Some(source) = hex_bytes(first, MAX_CODE_HEX_DIGITS) else {
            return Ok(Err("a code that is not a hexadecimal string"));
        };
        let declared_only = matches!(section, Section::Space) && map.width == 1;
        if source.len() != map.width && !declared_only {
            return Ok(Err(map.mismatch()));
        }
        let source = code_value(&source);
        let Some(second) = next_token(lexer, control)? else {
            return Ok(Err("a section that never ends"));
        };
        match section {
            Section::Space => {
                if hex_bytes(second, MAX_CODE_HEX_DIGITS)
                    .is_none_or(|end| end.len() != map.width && !declared_only)
                {
                    return Ok(Err(map.mismatch()));
                }
            }
            Section::Char => {
                let Some(text) = hex_bytes(second, MAX_DESTINATION_HEX_DIGITS).and_then(utf16)
                else {
                    return Ok(Err(not_utf16(second)));
                };
                map.assign(source, text)?;
            }
            Section::Range => {
                let Some(last) =
                    hex_bytes(second, MAX_CODE_HEX_DIGITS).filter(|last| last.len() == map.width)
                else {
                    return Ok(Err(map.mismatch()));
                };
                let Some(third) = next_token(lexer, control)? else {
                    return Ok(Err("a section that never ends"));
                };
                if let Err(reason) =
                    read_range(lexer, (source, code_value(&last)), third, map, control)?
                {
                    return Ok(Err(reason));
                }
            }
        }
    }
}

fn read_range(
    lexer: &mut Lexer<'_>,
    (first, last): (u16, u16),
    destination: &[u8],
    map: &mut ToUnicode,
    control: &WorkControl,
) -> Result<Result<(), &'static str>, SafetyError> {
    if destination == b"[" {
        let mut code = Some(first);
        loop {
            let Some(token) = next_token(lexer, control)? else {
                return Ok(Err("a section that never ends"));
            };
            if token == b"]" {
                return Ok(Ok(()));
            }
            let Some(text) = hex_bytes(token, MAX_DESTINATION_HEX_DIGITS).and_then(utf16) else {
                return Ok(Err(not_utf16(token)));
            };
            if let Some(current) = code.filter(|current| *current <= last) {
                map.assign(current, text)?;
                code = current.checked_add(1);
            }
        }
    }
    let Some(start) =
        hex_bytes(destination, MAX_DESTINATION_HEX_DIGITS).filter(|start| start.len() >= 2)
    else {
        return Ok(Err(not_utf16(destination)));
    };
    let tail = start.len() - 2;
    let base = u16::from_be_bytes([start[tail], start[tail + 1]]);
    for code in first..=last {
        let Some(unit) = base.checked_add(code - first) else {
            return Ok(Err("a destination range that runs past U+FFFF"));
        };
        let mut bytes = start.clone();
        bytes[tail..].copy_from_slice(&unit.to_be_bytes());
        let Some(text) = utf16(bytes) else {
            return Ok(Err(not_utf16(destination)));
        };
        map.assign(code, text)?;
    }
    Ok(Ok(()))
}

fn next_token<'a>(
    lexer: &mut Lexer<'a>,
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    match lexer.syntax_token(control) {
        Err(error) if tolerated_content_error(&error) => Ok(Some(b"<".as_slice())),
        token => token,
    }
}

fn hex_bytes(token: &[u8], max_digits: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut high = None;
    let mut digits = 0usize;
    for byte in token.strip_prefix(b"<")?.strip_suffix(b">")? {
        if is_pdf_whitespace(*byte) {
            continue;
        }
        digits += 1;
        if digits > max_digits {
            return None;
        }
        let digit = (*byte as char).to_digit(16)? as u8;
        match high.take() {
            Some(high) => bytes.push(high << 4 | digit),
            None => high = Some(digit),
        }
    }
    bytes.extend(high.map(|high| high << 4));
    Some(bytes)
}

fn not_utf16(token: &[u8]) -> &'static str {
    let digits = token
        .strip_prefix(b"<")
        .and_then(|rest| rest.strip_suffix(b">"))
        .map(|inner| inner.iter().filter(|byte| !is_pdf_whitespace(**byte)));
    match digits {
        Some(digits) if digits.clone().all(u8::is_ascii_hexdigit) && digits.clone().count() % 2 == 1 => {
            "a destination that is not UTF-16 text (an odd digit count, such as five digits spelling a code point above U+FFFF, is not UTF-16BE)"
        }
        _ => "a destination that is not UTF-16 text",
    }
}

fn code_value(bytes: &[u8]) -> u16 {
    bytes
        .iter()
        .fold(0u16, |value, byte| value << 8 | u16::from(*byte))
}

fn utf16(bytes: Vec<u8>) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    char::decode_utf16(
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]])),
    )
    .collect::<Result<String, _>>()
    .ok()
    .map(|text| in_visual_order(fold_presentation_forms(&text)))
}

pub(super) fn fold_presentation_forms(text: &str) -> String {
    let mut folded = String::new();
    for character in text.chars() {
        match FOLDS.binary_search_by_key(&character, |(from, _)| *from) {
            Ok(index) => folded.push_str(FOLDS[index].1),
            Err(_) => folded.push(character),
        }
    }
    folded
}

fn in_visual_order(text: String) -> String {
    let arabic_letter = |character: char| {
        character == ' '
            || ('\u{0600}'..='\u{08FF}').contains(&character) && character.is_alphabetic()
    };
    if text.chars().nth(1).is_some() && text.chars().all(arabic_letter) {
        text.chars().rev().collect()
    } else {
        text
    }
}
