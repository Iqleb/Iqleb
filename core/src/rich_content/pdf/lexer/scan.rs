use super::*;

impl<'a> Lexer<'a> {
    pub(in crate::rich_content::pdf) fn syntax_token(
        &mut self,
        control: &WorkControl,
    ) -> Result<Option<&'a [u8]>, SafetyError> {
        #[cfg(test)]
        let entry = self.position;
        self.skip_whitespace_and_comments(control)?;
        let start = self.position;
        let Some(byte) = self.bytes.get(start).copied() else {
            return Ok(None);
        };
        self.position += 1;
        match byte {
            b'<' | b'>' if self.bytes.get(self.position) == Some(&byte) => self.position += 1,
            b'(' => {
                let mut depth = 1usize;
                while depth > 0 {
                    control.checkpoint()?;
                    match self.bytes.get(self.position) {
                        Some(b'\\') => self.position += 1,
                        Some(b'(') => depth += 1,
                        Some(b')') => depth -= 1,
                        None => {
                            return Err(damaged_dictionary(
                                "a string in a dictionary is not closed",
                            ))
                        }
                        _ => {}
                    }
                    self.position += 1;
                }
            }
            b'<' => {
                while self.bytes.get(self.position) != Some(&b'>') {
                    control.checkpoint()?;
                    if self.position >= self.bytes.len() {
                        return Err(damaged_dictionary(
                            "a hex string in a dictionary is not closed",
                        ));
                    }
                    self.position += 1;
                }
                self.position += 1;
            }
            b'[' | b']' | b'>' => {}
            _ => {
                while self
                    .bytes
                    .get(self.position)
                    .is_some_and(|byte| !is_pdf_delimiter(*byte))
                {
                    control.checkpoint()?;
                    self.position += 1;
                }
            }
        }
        #[cfg(test)]
        SCAN_STEPS.set(SCAN_STEPS.get() + 1 + self.position - entry);
        Ok(Some(&self.bytes[start..self.position]))
    }

    pub(in crate::rich_content::pdf) fn skip_value(
        &mut self,
        control: &WorkControl,
        depth: usize,
    ) -> Result<(), SafetyError> {
        if depth > 64 {
            return Err(SafetyError::limit(
                "pdf-contents",
                "dictionary nesting",
                depth as u64,
                64,
            ));
        }
        let token = self
            .syntax_token(control)?
            .ok_or_else(|| damaged_dictionary("a dictionary key has no value"))?;
        if token == b"[" || token == b"<<" {
            let close = if token == b"[" {
                b"]".as_slice()
            } else {
                b">>".as_slice()
            };
            loop {
                let position = self.position;
                if self.syntax_token(control)? == Some(close) {
                    break;
                }
                self.position = position;
                self.skip_value(control, depth + 1)?;
            }
        } else if matches!(token, b"]" | b">>") {
            return Err(damaged_dictionary(
                "a dictionary closes where a value was expected",
            ));
        } else if parse_u32(token).is_some() {
            let position = self.position;
            if self.syntax_token(control)?.and_then(parse_u16).is_none()
                || self.syntax_token(control)? != Some(b"R")
            {
                self.position = position;
            }
        }
        Ok(())
    }

    pub(in crate::rich_content::pdf) fn next(
        &mut self,
        budget: &mut PdfBudget<'_>,
        control: &WorkControl,
        depth: usize,
    ) -> Result<Option<Token>, SafetyError> {
        control.checkpoint()?;
        self.skip_whitespace_and_comments(control)?;
        let Some(byte) = self.bytes.get(self.position).copied() else {
            return Ok(None);
        };
        match byte {
            b'/' => self.name(control).map(Some),
            b'(' => self.text(budget, control).map(Some),
            b'[' => self.array(budget, control, depth).map(Some),
            b']' => Err(malformed("unexpected PDF array terminator")),
            b'<' if self.bytes.get(self.position + 1) == Some(&b'<') && depth == 0 => {
                self.marked_properties(control).map(Some)
            }
            b'<' if self.bytes.get(self.position + 1) == Some(&b'<') => {
                Err(marked_properties_refusal("a dictionary nested in an array"))
            }
            b'<' => self.hex_text(budget, control).map(Some),
            _ => self.word(control).map(Some),
        }
    }

    fn marked_properties(&mut self, control: &WorkControl) -> Result<Token, SafetyError> {
        self.syntax_token(control)?;
        let mut seen: Vec<String> = Vec::new();
        let mut mcid = None;
        let mut bracket = None;
        loop {
            let key = self
                .syntax_token(control)?
                .ok_or_else(|| marked_properties_refusal("an unterminated dictionary"))?;
            if key == b">>" && !seen.is_empty() {
                return Ok(Token::Properties(mcid, bracket));
            }
            let Some(name) = key.strip_prefix(b"/") else {
                return Err(marked_properties_refusal(
                    "a dictionary entry that is not a name key",
                ));
            };
            let name = std::str::from_utf8(name)
                .map(unescaped_name)
                .unwrap_or_default();
            let expected = match name.as_str() {
                "MCID" => "a plain non-negative integer that fits 32 bits",
                "ActualText" | "Alt" | "E" | "Lang" => "a string",
                "Type" | "Subtype" => "a name of at most 64 characters",
                "BBox" => "an array of at most 8 numbers",
                "Attached" => "an array of at most 8 names of at most 64 characters",
                _ => return Err(named_key_refusal(key)),
            };
            if seen.contains(&name) {
                return Err(named_key_refusal(key));
            }
            let value = self.syntax_token(control)?;
            let valid = match name.as_str() {
                "BBox" => self.short_array(control, value, is_number)?,
                "Attached" => self.short_array(control, value, is_short_name)?,
                _ => value.is_some_and(|value| match (name.as_str(), value.get(..2)) {
                    ("MCID", _) => {
                        value.iter().all(u8::is_ascii_digit) && parse_u32(value).is_some()
                    }
                    ("Type" | "Subtype", _) => is_short_name(value),
                    (_, Some(b"<<")) => false,
                    _ => value.starts_with(b"(") || value.starts_with(b"<"),
                }),
            };
            if valid {
                if name == "MCID" {
                    mcid = value.and_then(parse_u32);
                } else if name == "ActualText" {
                    bracket = value.and_then(single_bracket);
                }
                seen.push(name);
                continue;
            }
            return Err(marked_properties_refusal(&format!(
                "{} value that is not {expected}",
                shown(key)
            )));
        }
    }

    fn short_array(
        &mut self,
        control: &WorkControl,
        open: Option<&[u8]>,
        element: fn(&[u8]) -> bool,
    ) -> Result<bool, SafetyError> {
        if open != Some(b"[") {
            return Ok(false);
        }
        for _ in 0..MARKED_ARRAY_ELEMENTS {
            match self.syntax_token(control)? {
                Some(b"]") => return Ok(true),
                Some(token) if element(token) => {}
                _ => return Ok(false),
            }
        }
        Ok(self.syntax_token(control)? == Some(b"]"))
    }

    pub(in crate::rich_content::pdf) fn skip_whitespace_and_comments(
        &mut self,
        control: &WorkControl,
    ) -> Result<(), SafetyError> {
        loop {
            control.checkpoint()?;
            while self
                .bytes
                .get(self.position)
                .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == 0)
            {
                self.position += 1;
            }
            if self.bytes.get(self.position) != Some(&b'%') {
                return Ok(());
            }
            while self
                .bytes
                .get(self.position)
                .is_some_and(|byte| *byte != b'\n' && *byte != b'\r')
            {
                self.position += 1;
            }
        }
    }
}

const MARKED_ARRAY_ELEMENTS: usize = 8;
const MARKED_NAME_CHARACTERS: usize = 64;

fn single_bracket(value: &[u8]) -> Option<char> {
    let bytes = match value {
        [b'(', inner @ .., b')'] => literal_bytes(inner),
        [b'<', inner @ .., b'>'] => hex_bytes(inner)?,
        _ => return None,
    };
    let mut characters = match bytes.as_slice() {
        [0xfe, 0xff, rest @ ..] => char::decode_utf16(
            rest.as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]])),
        )
        .map(Result::ok)
        .collect::<Option<Vec<char>>>()?
        .into_iter(),
        other => other
            .iter()
            .map(|byte| char::from(*byte))
            .collect::<Vec<char>>()
            .into_iter(),
    };
    characters
        .next()
        .filter(|character| characters.next().is_none() && is_mirrored_bracket(*character))
}

fn literal_bytes(inner: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut rest = inner.iter().copied().peekable();
    while let Some(byte) = rest.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        match rest.next() {
            Some(first @ b'0'..=b'7') => {
                let mut value = u32::from(first - b'0');
                for _ in 0..2 {
                    match rest.next_if(|digit| matches!(digit, b'0'..=b'7')) {
                        Some(digit) => value = value * 8 + u32::from(digit - b'0'),
                        None => break,
                    }
                }
                bytes.push((value & 0xff) as u8);
            }
            Some(b'n') => bytes.push(b'\n'),
            Some(b'r') => bytes.push(b'\r'),
            Some(b't') => bytes.push(b'\t'),
            Some(b'b') => bytes.push(8),
            Some(b'f') => bytes.push(12),
            Some(b'\n' | b'\r') | None => {}
            Some(other) => bytes.push(other),
        }
    }
    bytes
}

fn hex_bytes(inner: &[u8]) -> Option<Vec<u8>> {
    let mut digits = inner
        .iter()
        .filter(|byte| !byte.is_ascii_whitespace())
        .map(|byte| char::from(*byte).to_digit(16));
    let mut bytes = Vec::new();
    while let Some(high) = digits.next() {
        let low = digits.next().unwrap_or(Some(0))?;
        bytes.push((high? * 16 + low) as u8);
    }
    Some(bytes)
}

fn is_short_name(token: &[u8]) -> bool {
    token.starts_with(b"/") && token.len() <= MARKED_NAME_CHARACTERS + 1
}

fn is_number(token: &[u8]) -> bool {
    token.len() <= MARKED_NAME_CHARACTERS
        && token.iter().any(u8::is_ascii_digit)
        && token
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'+' | b'-' | b'.'))
        && token[1..].iter().all(|byte| !matches!(byte, b'+' | b'-'))
        && token.iter().filter(|byte| **byte == b'.').count() <= 1
}

fn shown(token: &[u8]) -> String {
    String::from_utf8_lossy(token).chars().take(64).collect()
}

fn named_key_refusal(key: &[u8]) -> SafetyError {
    marked_properties_refusal(&format!("the key {}", shown(key)))
}

pub(in crate::rich_content::pdf) fn marked_properties_refusal(found: &str) -> SafetyError {
    unsupported(format!(
        "marked-content property dictionaries are outside the bounded PDF-1 subset except /MCID with a non-negative integer, the string hints /ActualText, /Alt, /E and /Lang, the names /Type and /Subtype, and the short arrays /BBox and /Attached before BDC: found {found}"
    ))
}
