use super::{RtfReadError, MAX_CONTROL_WORD_BYTES, MAX_PARAMETER_DIGITS};

pub(super) enum Token<'a> {
    GroupStart,
    GroupEnd,
    Word {
        name: &'a str,
        parameter: Option<i32>,
    },
    Symbol(u8),
    Hex(u8),
    Byte(u8),
    Binary(&'a [u8]),
}

pub(super) struct Lexer<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    pub(super) fn next(&mut self) -> Result<Option<Token<'a>>, RtfReadError> {
        loop {
            let Some(&byte) = self.bytes.get(self.position) else {
                return Ok(None);
            };
            self.position += 1;
            match byte {
                b'\r' | b'\n' => {}
                b'{' => return Ok(Some(Token::GroupStart)),
                b'}' => return Ok(Some(Token::GroupEnd)),
                b'\\' => {
                    if let Some(token) = self.escape()? {
                        return Ok(Some(token));
                    }
                }
                _ => return Ok(Some(Token::Byte(byte))),
            }
        }
    }

    fn escape(&mut self) -> Result<Option<Token<'a>>, RtfReadError> {
        let Some(&byte) = self.bytes.get(self.position) else {
            return Ok(None);
        };
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' => self.word().map(Some),
            b'\'' => {
                self.position += 1;
                let digits = self.bytes.get(self.position..self.position + 2);
                let value = digits.and_then(|pair| {
                    let text = std::str::from_utf8(pair).ok()?;
                    u8::from_str_radix(text, 16).ok()
                });
                Ok(value.map(|value| {
                    self.position += 2;
                    Token::Hex(value)
                }))
            }
            b'\r' | b'\n' => {
                self.position += 1;
                Ok(Some(Token::Word {
                    name: "par",
                    parameter: None,
                }))
            }
            _ => {
                self.position += 1;
                Ok(Some(Token::Symbol(byte)))
            }
        }
    }

    fn word(&mut self) -> Result<Token<'a>, RtfReadError> {
        let start = self.position;
        while self
            .bytes
            .get(self.position)
            .is_some_and(u8::is_ascii_alphabetic)
        {
            self.position += 1;
        }
        if self.position - start > MAX_CONTROL_WORD_BYTES {
            return Err(RtfReadError::LimitExceeded {
                resource: "control word length",
                limit: MAX_CONTROL_WORD_BYTES,
            });
        }
        let name = std::str::from_utf8(&self.bytes[start..self.position])
            .expect("control words are ASCII letters");
        let parameter = self.parameter()?;
        if self.bytes.get(self.position) == Some(&b' ') {
            self.position += 1;
        }
        if name == "bin" {
            let length = usize::try_from(parameter.unwrap_or(0)).unwrap_or(0);
            let end = self
                .position
                .checked_add(length)
                .filter(|end| *end <= self.bytes.len())
                .ok_or(RtfReadError::Truncated)?;
            let payload = &self.bytes[self.position..end];
            self.position = end;
            return Ok(Token::Binary(payload));
        }
        Ok(Token::Word { name, parameter })
    }

    fn parameter(&mut self) -> Result<Option<i32>, RtfReadError> {
        let negative = self.bytes.get(self.position) == Some(&b'-');
        let digits_start = self.position + usize::from(negative);
        let mut end = digits_start;
        while self.bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        if end == digits_start {
            return Ok(None);
        }
        if end - digits_start > MAX_PARAMETER_DIGITS {
            return Err(RtfReadError::LimitExceeded {
                resource: "control word parameter length",
                limit: MAX_PARAMETER_DIGITS,
            });
        }
        self.position = end;
        let magnitude: i64 = std::str::from_utf8(&self.bytes[digits_start..end])
            .expect("digits are ASCII")
            .parse()
            .expect("at most ten digits fit in i64");
        let value = if negative { -magnitude } else { magnitude };
        Ok(Some(
            value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        ))
    }
}
