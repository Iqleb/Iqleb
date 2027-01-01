use std::io::BufRead;

use super::super::errors::invalid_json;
use super::super::strict::{open_at_end, serde_failure, Skip};
use super::super::tree::{retry_with_placeholder_overflow, Literals};
use super::super::{record_too_large, MAX_JSON_RECORD_BYTES};
use super::{is_json_whitespace, ArraySplitter};
use crate::{Detail, IqlebError, Ours, Position};

impl<R: BufRead> ArraySplitter<R> {
    fn value_too_large(&self) -> IqlebError {
        match &self.member_key {
            Some(key) => {
                let limit = super::guard::human_bytes(MAX_JSON_RECORD_BYTES as u64);
                let key = key.clone();
                invalid_json(
                    &self.path,
                    Detail::ours(Ours::JsonMemberTooLarge { key, limit }),
                )
            }
            None => record_too_large(&self.path, Position::Record(self.record_idx)),
        }
    }

    fn expected_value(&mut self) -> IqlebError {
        let (line, col) = (self.line, self.col);
        self.invalid(Detail::name("JSON"), Ours::JsonExpectedValue { line, col })
    }

    pub(super) fn read_and_validate_value(&mut self) -> Result<(), IqlebError> {
        self.read_value()?;
        if let Some(error) = super::encoding::invalid_utf8_in(&self.path, &self.buf, self.elem_line)
        {
            return Err(error);
        }
        serde_json::from_slice::<Skip>(&self.buf)
            .or_else(|e| {
                retry_with_placeholder_overflow(
                    &self.buf,
                    e,
                    &Literals::new(&self.buf),
                    |_, bytes| serde_json::from_slice::<Skip>(bytes),
                )
            })
            .map_err(|e| serde_failure(&self.path, &e, &self.buf, self.elem_line, self.elem_col))?;
        Ok(())
    }

    pub(super) fn skip_value(&mut self) -> Result<(), IqlebError> {
        self.skip_json_whitespace()?;
        if matches!(self.peek()?, None | Some(b',' | b']' | b'}')) {
            return Err(self.expected_value());
        }
        self.discard = true;
        let skipped = self.read_value();
        self.discard = false;
        skipped
    }

    pub(super) fn read_value(&mut self) -> Result<(), IqlebError> {
        self.buf.clear();
        self.skip_json_whitespace()?;
        self.elem_line = self.line;
        self.elem_col = self.col;
        let Some(first) = self.peek()? else {
            return Err(self.expected_value());
        };
        match first {
            b'"' => self.read_quoted_value()?,
            b'{' | b'[' => self.read_structural_value()?,
            _ => self.read_scalar_value()?,
        }
        if self.buf.is_empty() && !self.discard {
            return Err(self.expected_value());
        }
        Ok(())
    }

    fn absorb_value_run(
        &mut self,
        scan: impl FnMut(&[u8]) -> (usize, bool),
    ) -> Result<Absorbed, IqlebError> {
        let (held, limit) = if self.discard {
            (None, usize::MAX)
        } else {
            (Some(&mut self.buf), MAX_JSON_RECORD_BYTES)
        };
        absorb_run(
            &mut self.reader,
            held,
            &mut self.line,
            &mut self.col,
            limit,
            scan,
        )
        .map_err(|e| self.trip.promote(IqlebError::io(&self.path, e)))
    }

    fn read_quoted_value(&mut self) -> Result<(), IqlebError> {
        self.buf.push(b'"');
        self.bump();
        let mut escaped = false;
        loop {
            let step = self.absorb_value_run(|filled| {
                let mut i = 0;
                while i < filled.len() {
                    if escaped {
                        escaped = false;
                        i += 1;
                        continue;
                    }
                    match memchr::memchr2(b'"', b'\\', &filled[i..]) {
                        Some(offset) => {
                            let at = i + offset;
                            if filled[at] == b'"' {
                                return (at + 1, true);
                            }
                            escaped = true;
                            i = at + 1;
                        }
                        None => return (filled.len(), false),
                    }
                }
                (filled.len(), false)
            })?;
            match step {
                Absorbed::Continued => {}
                Absorbed::Stopped => return Ok(()),
                Absorbed::Eof => return Err(self.cut_short(true)),
                Absorbed::Overflow => return Err(self.value_too_large()),
            }
        }
    }

    fn cut_short(&mut self, in_string: bool) -> IqlebError {
        let open = open_at_end(&self.buf, in_string);
        match open {
            Some(open) => self.invalid(
                Detail::name("JSON"),
                Ours::JsonCutShort {
                    open,
                    line: self.line,
                    col: self.col,
                },
            ),
            None => self.invalid(Detail::name("JSON"), Ours::JsonArrayNotClosed),
        }
    }

    fn read_structural_value(&mut self) -> Result<(), IqlebError> {
        let mut depth = 0u32;
        let mut in_string = false;
        let mut escaped = false;
        let mut stray = false;
        loop {
            let step = self.absorb_value_run(|filled| {
                let mut i = 0;
                while i < filled.len() {
                    if in_string {
                        if escaped {
                            escaped = false;
                            i += 1;
                            continue;
                        }
                        match memchr::memchr2(b'"', b'\\', &filled[i..]) {
                            Some(offset) => {
                                let at = i + offset;
                                if filled[at] == b'"' {
                                    in_string = false;
                                } else {
                                    escaped = true;
                                }
                                i = at + 1;
                            }
                            None => return (filled.len(), false),
                        }
                        continue;
                    }
                    let b = filled[i];
                    i += 1;
                    match b {
                        b'"' => in_string = true,
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            if depth == 0 {
                                stray = true;
                                return (i, true);
                            }
                            depth -= 1;
                            if depth == 0 {
                                return (i, true);
                            }
                        }
                        _ => {}
                    }
                }
                (filled.len(), false)
            })?;
            match step {
                Absorbed::Continued => {}
                Absorbed::Stopped if stray => return Err(self.expected_value()),
                Absorbed::Stopped => return Ok(()),
                Absorbed::Eof => return Err(self.cut_short(in_string)),
                Absorbed::Overflow => return Err(self.value_too_large()),
            }
        }
    }

    fn read_scalar_value(&mut self) -> Result<(), IqlebError> {
        loop {
            let step = self.absorb_value_run(|filled| {
                match filled
                    .iter()
                    .position(|&b| is_json_whitespace(b) || matches!(b, b',' | b']' | b'}'))
                {
                    Some(i) => (i, true),
                    None => (filled.len(), false),
                }
            })?;
            match step {
                Absorbed::Continued => {}
                Absorbed::Stopped | Absorbed::Eof => return Ok(()),
                Absorbed::Overflow => return Err(self.value_too_large()),
            }
        }
    }
}

pub(super) enum Absorbed {
    Eof,
    Overflow,
    Stopped,
    Continued,
}

pub(super) fn absorb_run<R: BufRead>(
    reader: &mut R,
    out: Option<&mut Vec<u8>>,
    line: &mut usize,
    col: &mut usize,
    limit: usize,
    mut scan: impl FnMut(&[u8]) -> (usize, bool),
) -> std::io::Result<Absorbed> {
    let filled = reader.fill_buf()?;
    if filled.is_empty() {
        return Ok(Absorbed::Eof);
    }
    let (mut take, stop) = scan(filled);
    let room = limit.saturating_sub(out.as_ref().map_or(0, |held| held.len()));
    let overflow = take > room;
    if overflow {
        take = room + 1;
    }
    let taken = &filled[..take];
    let newlines = memchr::memchr_iter(b'\n', taken).count();
    let after_newline = memchr::memrchr(b'\n', taken).map(|i| take - i);
    if let Some(held) = out {
        held.extend_from_slice(taken);
    }
    reader.consume(take);
    *line += newlines;
    match after_newline {
        Some(column) => *col = column,
        None => *col += take,
    }
    Ok(if overflow {
        Absorbed::Overflow
    } else if stop {
        Absorbed::Stopped
    } else {
        Absorbed::Continued
    })
}
