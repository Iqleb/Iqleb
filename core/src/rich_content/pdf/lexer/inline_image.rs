use super::*;

impl<'a> Lexer<'a> {
    pub(in crate::rich_content::pdf) fn inline_image(
        &mut self,
        control: &WorkControl,
        scan: &mut InlineScan,
    ) -> Result<ImageSource, SafetyError> {
        let origin = self.position;
        match self.read_inline_image(control, scan) {
            Err(error)
                if matches!(
                    error.code(),
                    SafetyCode::Malformed | SafetyCode::UnsupportedContent
                ) =>
            {
                self.position = origin;
                Ok(ImageSource::InlineUnreadable)
            }
            other => other,
        }
    }

    fn read_inline_image(
        &mut self,
        control: &WorkControl,
        scan: &mut InlineScan,
    ) -> Result<ImageSource, SafetyError> {
        let mut entries: Vec<(&'a [u8], &'a [u8])> = Vec::new();
        loop {
            let key = self
                .syntax_token(control)?
                .ok_or_else(|| malformed("unterminated PDF inline image dictionary"))?;
            if key == b"ID" {
                break;
            }
            if !key.starts_with(b"/") || entries.len() >= 64 {
                return Err(malformed("invalid PDF inline image dictionary"));
            }
            let start = self.position;
            self.skip_value(control, 0)?;
            entries.push((key, self.bytes[start..self.position].trim_ascii()));
        }
        let find = |short: &[u8], long: &[u8]| {
            entries
                .iter()
                .find(|(key, _)| key[1..] == *short || key[1..] == *long)
                .map(|(_, value)| *value)
        };
        let number = |short: &[u8], long: &[u8]| {
            find(short, long)
                .and_then(parse_u32)
                .map(|value| value as usize)
        };
        let width = number(b"W", b"Width");
        let height = number(b"H", b"Height");
        let filter = find(b"F", b"Filter");
        let mask = find(b"IM", b"ImageMask") == Some(b"true");
        let decode_identity = find(b"D", b"Decode").is_none_or(|decode| {
            decode_keeps_colours(
                decode,
                find(b"CS", b"ColorSpace").and_then(color_components),
            )
        });
        let jpeg = !mask
            && (single_filter(filter, b"/DCT", control)?
                || single_filter(filter, b"/DCTDecode", control)?);
        let terminator = match first_filter(filter, control)? {
            Some(b"/AHx" | b"/ASCIIHexDecode") => Some(&b">"[..]),
            Some(b"/A85" | b"/ASCII85Decode") => Some(&b"~>"[..]),
            _ => None,
        };
        let raw_length = if filter.is_none() {
            let bits = if mask {
                Some(1)
            } else {
                number(b"BPC", b"BitsPerComponent")
            };
            let components = if mask {
                Some(1)
            } else {
                find(b"CS", b"ColorSpace").and_then(color_components)
            };
            width.zip(height).zip(bits.zip(components)).and_then(
                |((width, height), (bits, components))| {
                    width
                        .checked_mul(bits)?
                        .checked_mul(components)?
                        .div_ceil(8)
                        .checked_mul(height)
                },
            )
        } else {
            None
        };
        let declared = number(b"L", b"Length").or(raw_length);
        let mut start = self.position;
        let skipped = self
            .bytes
            .get(start)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == 0);
        if skipped {
            start += 1;
        }
        let crlf =
            skipped && self.bytes[start - 1] == b'\r' && self.bytes.get(start) == Some(&b'\n');
        let (first, end, next) =
            self.inline_image_end(start, crlf, declared, terminator, scan, control)?;
        self.position = next;
        Ok(match (jpeg, width, height) {
            (true, Some(_), Some(_)) if !decode_identity => ImageSource::InlineDecoded,
            (true, Some(width), Some(height)) => ImageSource::InlineJpeg {
                width: width as i64,
                height: height as i64,
                bytes: self.bytes[first..end].to_vec(),
            },
            _ => ImageSource::InlineOther,
        })
    }

    fn inline_image_end(
        &self,
        start: usize,
        crlf: bool,
        declared: Option<usize>,
        terminator: Option<&[u8]>,
        scan: &mut InlineScan,
        control: &WorkControl,
    ) -> Result<(usize, usize, usize), SafetyError> {
        let bytes = self.bytes;
        let is_blank = |byte: u8| byte.is_ascii_whitespace() || byte == 0;
        let marker_after = |end: usize| {
            let mut marker = end;
            while bytes.get(marker).copied().is_some_and(is_blank) {
                marker += 1;
            }
            (bytes.get(marker..marker + 2) == Some(b"EI")
                && bytes
                    .get(marker + 2)
                    .is_none_or(|byte| is_pdf_delimiter(*byte)))
            .then_some(marker + 2)
        };
        let firsts = [start, start + 1];
        let firsts = &firsts[..1 + usize::from(crlf)];
        if let Some(length) = declared {
            for &first in firsts {
                if let Some(end) = first.checked_add(length).filter(|end| *end <= bytes.len()) {
                    if let Some(next) = marker_after(end) {
                        return Ok((first, end, next));
                    }
                }
            }
        }
        let first = firsts[firsts.len() - 1];
        if scan.end.is_some_and(|missing| first >= missing) {
            return Err(malformed("unterminated PDF inline image"));
        }
        if let Some(terminator) = terminator {
            let cached = &mut scan.terminator[terminator.len() - 1];
            let found = match *cached {
                Some((from, found)) if first >= from && found.is_none_or(|at| first <= at) => found,
                _ => {
                    let found = find_subslice_checked(&bytes[first..], terminator, control)?
                        .map(|offset| first + offset);
                    *cached = Some((first, found));
                    found
                }
            };
            let limit =
                next_inline_image(&bytes[first..], control)?.map_or(bytes.len(), |at| first + at);
            if let Some(at) = found.filter(|at| *at < limit) {
                let end = at + terminator.len();
                if let Some(next) = marker_after(end) {
                    return Ok((first, end, next));
                }
            }
        }
        for index in first..bytes.len().saturating_sub(1) {
            if index.is_multiple_of(64 * 1024) {
                control.checkpoint()?;
            }
            if bytes[index] != b'E'
                || bytes[index + 1] != b'I'
                || (index > first && !is_blank(bytes[index - 1]))
                || bytes
                    .get(index + 2)
                    .is_some_and(|byte| !is_pdf_delimiter(*byte))
                || !plausible_after_inline_image(
                    &bytes[(index + 2).min(bytes.len())..bytes.len().min(index + 66)],
                )
            {
                continue;
            }
            let end = if index > first { index - 1 } else { index };
            return Ok((first, end, index + 2));
        }
        scan.end = Some(first);
        Err(malformed("unterminated PDF inline image"))
    }
}
