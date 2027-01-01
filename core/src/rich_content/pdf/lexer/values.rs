use super::*;

impl<'a> Lexer<'a> {
    pub(super) fn name(&mut self, control: &WorkControl) -> Result<Token, SafetyError> {
        self.position += 1;
        let start = self.position;
        while self
            .bytes
            .get(self.position)
            .is_some_and(|byte| !is_pdf_delimiter(*byte))
        {
            control.checkpoint()?;
            if self.position - start >= MAX_LITERAL_BYTES {
                return Err(SafetyError::limit(
                    "pdf-content",
                    "name bytes",
                    (self.position - start) as u64 + 1,
                    MAX_LITERAL_BYTES as u64,
                ));
            }
            self.position += 1;
        }
        let name = std::str::from_utf8(&self.bytes[start..self.position])
            .map_err(|_| unsupported("non-UTF-8 PDF name"))?;
        Ok(Token::Name(unescaped_name(name)))
    }

    pub(super) fn text(
        &mut self,
        budget: &mut PdfBudget<'_>,
        control: &WorkControl,
    ) -> Result<Token, SafetyError> {
        self.position += 1;
        let mut nesting = 1usize;
        let mut raw = Vec::new();
        while let Some(byte) = self.bytes.get(self.position).copied() {
            control.checkpoint()?;
            self.position += 1;
            match byte {
                b'\\' => {
                    let escaped = self
                        .bytes
                        .get(self.position)
                        .copied()
                        .ok_or_else(|| malformed("unterminated PDF string escape"))?;
                    self.position += 1;
                    match escaped {
                        b'\n' => {}
                        b'\r' => {
                            if self.bytes.get(self.position) == Some(&b'\n') {
                                self.position += 1;
                            }
                        }
                        b'0'..=b'7' => {
                            let mut value = u16::from(escaped - b'0');
                            for _ in 0..2 {
                                let Some(digit @ b'0'..=b'7') =
                                    self.bytes.get(self.position).copied()
                                else {
                                    break;
                                };
                                value = value * 8 + u16::from(digit - b'0');
                                self.position += 1;
                            }
                            reserve_literal_byte(raw.len(), budget)?;
                            raw.push(value as u8);
                        }
                        other => {
                            reserve_literal_byte(raw.len(), budget)?;
                            raw.push(match other {
                                b'n' => b'\n',
                                b'r' => b'\r',
                                b't' => b'\t',
                                b'b' => 0x08,
                                b'f' => 0x0c,
                                other => other,
                            });
                        }
                    }
                }
                b'(' => {
                    nesting += 1;
                    if nesting > 32 {
                        return Err(SafetyError::limit(
                            "pdf-content",
                            "literal string nesting",
                            nesting as u64,
                            32,
                        ));
                    }
                    reserve_literal_byte(raw.len(), budget)?;
                    raw.push(byte);
                }
                b')' => {
                    nesting -= 1;
                    if nesting == 0 {
                        return Ok(Token::Text(
                            raw.into_iter().map(char::from).collect(),
                            false,
                        ));
                    }
                    reserve_literal_byte(raw.len(), budget)?;
                    raw.push(byte);
                }
                other => {
                    reserve_literal_byte(raw.len(), budget)?;
                    raw.push(other);
                }
            }
        }
        Err(malformed("unterminated PDF literal string"))
    }

    pub(in crate::rich_content::pdf) fn hex_text(
        &mut self,
        budget: &mut PdfBudget<'_>,
        control: &WorkControl,
    ) -> Result<Token, SafetyError> {
        self.position += 1;
        let mut raw = String::new();
        let mut high = None;
        loop {
            control.checkpoint()?;
            let byte = self
                .bytes
                .get(self.position)
                .copied()
                .ok_or_else(|| malformed("unterminated PDF hex string"))?;
            self.position += 1;
            if byte == b'>' {
                if let Some(high) = high {
                    reserve_literal_byte(raw.len(), budget)?;
                    raw.push(char::from(high << 4));
                }
                return Ok(Token::Text(raw, true));
            }
            if is_pdf_whitespace(byte) {
                continue;
            }
            let digit = (byte as char).to_digit(16).ok_or_else(|| {
                malformed("a PDF hex string holds a character that is not a hexadecimal digit")
            })? as u8;
            match high.take() {
                Some(high) => {
                    reserve_literal_byte(raw.len(), budget)?;
                    raw.push(char::from(high << 4 | digit));
                }
                None => high = Some(digit),
            }
        }
    }

    pub(super) fn array(
        &mut self,
        budget: &mut PdfBudget<'_>,
        control: &WorkControl,
        depth: usize,
    ) -> Result<Token, SafetyError> {
        if depth >= 32 {
            return Err(SafetyError::limit(
                "pdf-content",
                "array nesting",
                depth as u64 + 1,
                32,
            ));
        }
        self.position += 1;
        let mut values = Vec::new();
        loop {
            self.skip_whitespace_and_comments(control)?;
            if self.bytes.get(self.position) == Some(&b']') {
                self.position += 1;
                return Ok(Token::Array(values));
            }
            let token = self
                .next(budget, control, depth + 1)?
                .ok_or_else(|| malformed("unterminated PDF array"))?;
            values.push(token);
            if values.len() > 4_096 {
                return Err(SafetyError::limit(
                    "pdf-content",
                    "array elements",
                    values.len() as u64,
                    4_096,
                ));
            }
        }
    }

    pub(super) fn word(&mut self, control: &WorkControl) -> Result<Token, SafetyError> {
        let start = self.position;
        while self
            .bytes
            .get(self.position)
            .is_some_and(|byte| !is_pdf_delimiter(*byte))
        {
            control.checkpoint()?;
            if self.position - start >= MAX_LITERAL_BYTES {
                return Err(SafetyError::limit(
                    "pdf-content",
                    "operator bytes",
                    (self.position - start) as u64 + 1,
                    MAX_LITERAL_BYTES as u64,
                ));
            }
            self.position += 1;
        }
        if start == self.position {
            return Err(malformed("unsupported PDF content token"));
        }
        let value = std::str::from_utf8(&self.bytes[start..self.position])
            .map_err(|_| unsupported("non-UTF-8 PDF content operator"))?;
        if let Ok(number) = value.parse::<f64>() {
            Ok(Token::Number(number))
        } else {
            Ok(Token::Operator(value.to_owned()))
        }
    }
}
