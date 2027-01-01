use super::*;

#[derive(Debug)]
pub(in crate::rich_content) struct SymbolFont {
    name: &'static str,
    characters: &'static SymbolTable,
}

static SYMBOL_FONTS: [SymbolFont; 2] = [
    SymbolFont {
        name: "Symbol",
        characters: &SYMBOL_CHARACTERS,
    },
    SymbolFont {
        name: "Wingdings",
        characters: &WINGDINGS_CHARACTERS,
    },
];

impl SymbolFont {
    pub(in crate::rich_content) fn named(name: &str) -> Option<&'static Self> {
        SYMBOL_FONTS
            .iter()
            .find(|font| font.name.eq_ignore_ascii_case(name))
    }

    pub(in crate::rich_content) fn character(&self, code: u32) -> Option<char> {
        let entry = (code & 0xFF).checked_sub(0x20)?;
        char::from_u32(*self.characters.get(entry as usize)?).filter(|character| *character != '\0')
    }
}

pub(super) type FontSlot = Option<Option<&'static SymbolFont>>;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SymbolRunFonts {
    pub(super) ascii: FontSlot,
    pub(super) high: FontSlot,
}

impl SymbolRunFonts {
    pub(super) fn from_attributes(attributes: &BTreeMap<String, String>) -> Self {
        let font = |slot, theme| {
            if attributes.contains_key(theme) {
                return Some(None);
            }
            attributes.get(slot).map(|name| SymbolFont::named(name))
        };
        Self {
            ascii: font("ascii", "asciiTheme"),
            high: font("hAnsi", "hAnsiTheme"),
        }
    }

    pub(super) fn or(self, lower: Self) -> Self {
        Self {
            ascii: self.ascii.or(lower.ascii),
            high: self.high.or(lower.high),
        }
    }

    pub(super) fn any(&self) -> bool {
        self.ascii.flatten().is_some() || self.high.flatten().is_some()
    }

    pub(super) fn decode(
        &self,
        text: &str,
        part: &str,
        warnings: &mut Warnings,
    ) -> Result<String, SafetyError> {
        let (ascii, high) = (self.ascii.flatten(), self.high.flatten());
        let mut decoded = String::new();
        for character in text.chars() {
            let code = u32::from(character);
            let font = match code {
                0x20..=0x7E => ascii,
                0xA0..=0xFE => high,
                0xF020..=0xF0FF => high.or(ascii),
                _ => None,
            };
            let Some(font) = font else {
                decoded.push(character);
                continue;
            };
            let shown = font.character(code);
            if code <= 0xFE {
                decoded.push(character);
                if let Some(shown) = shown.filter(|shown| *shown != character) {
                    warnings
                        .symbol_letters
                        .entry((part.to_owned(), font.name))
                        .or_default()
                        .insert(character, shown);
                }
            } else if let Some(shown) = shown {
                decoded.push(shown);
            } else {
                warnings.unmapped_symbol(part, font.name, &format!("{code:04X}"))?;
            }
        }
        Ok(decoded)
    }
}

impl Warnings {
    pub(super) fn unmapped_symbol(
        &mut self,
        part: &str,
        font: &str,
        code: &str,
    ) -> Result<(), SafetyError> {
        self.unsupported(
            part,
            &format!("sym: {font} {code}").replace(char::is_control, ""),
            DiagnosticAction::Omitted,
            FidelityImpact::PartialContent,
            "This symbol is a private-use code without a mapping for its font, or not a valid Unicode character, and was omitted.",
            DocxReason::SymbolUnmapped
                .reason()
                .with("font", font.replace(char::is_control, ""))
                .with("code", code.replace(char::is_control, "")),
        )
    }

    pub(super) fn unmapped_symbol_field(
        &mut self,
        part: &str,
        field: &SymbolField,
    ) -> Result<(), SafetyError> {
        let name = (field.font.clone(), field.code.clone());
        if self.symbol_field_names.len() < MAX_NAMED_SYMBOL_FIELDS
            || self.symbol_field_names.contains(&name)
        {
            self.symbol_field_names.insert(name);
            self.unmapped_symbol(part, &field.font, &field.code)
        } else {
            self.unmapped_symbol(part, "\u{2026}", "\u{2026}")
        }
    }

    pub(super) fn note_symbol_letters(&mut self) -> Result<(), SafetyError> {
        for ((part, font), letters) in std::mem::take(&mut self.symbol_letters) {
            let letters = letters
                .iter()
                .map(|(stored, shown)| format!("{stored} \u{2192} {shown}"))
                .collect::<Vec<_>>()
                .join(", ");
            self.unsupported(
                &part,
                &format!("text in the {font} font"),
                DiagnosticAction::Normalized,
                FidelityImpact::PartialContent,
                &format!(
                    "Word may show these letters as other characters: {letters}. The output keeps the letters stored in the file."
                ),
                DocxReason::SymbolFontLetters
                    .reason()
                    .with("font", font)
                    .with("letters", letters.as_str()),
            )?;
        }
        Ok(())
    }
}

pub(super) fn symbol_character(font: &str, code: &str) -> Option<char> {
    let code = u32::from_str_radix(code, 16).ok()?;
    if let (Some(font), 0xF020..=0xF0FE | 0x20..=0xFE) = (SymbolFont::named(font), code) {
        return font.character(code);
    }
    char::from_u32(code).filter(|character| is_shown(*character))
}

fn is_shown(character: char) -> bool {
    let code = u32::from(character);
    let noncharacter = code & 0xFFFE == 0xFFFE || (0xFDD0..=0xFDEF).contains(&code);
    !(character.is_control() || (0xE000..=0xF8FF).contains(&code) || noncharacter)
}

const UNTABLED_SYMBOL_FONTS: [&str; 3] = ["Webdings", "Wingdings 2", "Wingdings 3"];
const MAX_FIELD_NAME_CHARS: usize = 64;
pub(in crate::rich_content) const MAX_NAMED_SYMBOL_FIELDS: usize = 32;

pub(in crate::rich_content) struct SymbolField {
    pub(in crate::rich_content) font: String,
    pub(in crate::rich_content) code: String,
    pub(in crate::rich_content) character: Option<char>,
}

impl SymbolField {
    pub(in crate::rich_content) fn parse(
        instruction: &str,
        ansi: impl Fn(u8) -> Option<char>,
    ) -> Option<Self> {
        let mut rest = instruction;
        if !field_token(&mut rest)??.1.eq_ignore_ascii_case("SYMBOL") {
            return None;
        }
        let (mut font, mut code, mut unicode, mut shift_jis) = ("", "", false, false);
        loop {
            rest = rest.trim_start();
            if let Some(switch) = rest.strip_prefix('\\') {
                let mut characters = switch.chars();
                let switch = characters.next().map(|switch| switch.to_ascii_lowercase());
                rest = characters.as_str();
                match switch {
                    Some('f') => font = field_token(&mut rest).flatten().map_or("", |name| name.1),
                    Some('s' | '*') => {
                        field_token(&mut rest);
                    }
                    Some('u') => unicode = true,
                    Some('j') => shift_jis = true,
                    _ => {}
                }
            } else {
                match field_token(&mut rest) {
                    Some(Some((_, word))) if code.is_empty() => code = word,
                    Some(Some(_)) => {}
                    _ => break,
                }
            }
        }
        let (digits, radix) = code
            .strip_prefix("0x")
            .or_else(|| code.strip_prefix("0X"))
            .map_or((code, 10), |digits| (digits, 16));
        let number = u32::from_str_radix(digits, radix);
        let character = number.ok().and_then(|number| {
            let symbol = matches!(number, 0x20..=0xFF | 0xF020..=0xF0FF);
            let shown = if unicode {
                char::from_u32(number)
            } else if shift_jis && number > 0x7F {
                None
            } else if let (Some(font), true) = (SymbolFont::named(font), symbol) {
                return font.character(number);
            } else if symbol
                && UNTABLED_SYMBOL_FONTS
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(font))
            {
                None
            } else {
                u8::try_from(number).map_or_else(|_| char::from_u32(number), ansi)
            };
            shown.filter(|character| is_shown(*character))
        });
        let named = |text: &str| {
            text.chars()
                .filter(|character| !character.is_control())
                .take(MAX_FIELD_NAME_CHARS)
                .collect()
        };
        Some(Self {
            font: named(font),
            code: named(code),
            character,
        })
    }
}
