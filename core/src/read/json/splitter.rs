use std::io::BufRead;
use std::path::{Path, PathBuf};

use self::value::{absorb_run, Absorbed};
use super::super::guard::ExpansionTrip;
use super::super::TextInput;
use super::errors::invalid_json;
use super::keys::KeyDigests;
use super::{encoding, guard, open_after_bom};
use crate::format::Compression;
use crate::{Detail, IqlebError, Note, Ours, ValueType};

mod lists;
mod navigate;
mod scan;
mod value;
mod wrapper_keys;

struct BadItem {
    record: usize,
    found: ValueType,
}

enum ObjectScan {
    Array(String, Vec<Note>),
    OnlyMixedArrays(String, BadItem),
    OnlyEmptyArrays,
    NoArray,
}

pub(super) enum TopLevel {
    Array,
    Wrapped(String, Vec<Note>),
}

pub(super) fn detect_top_level(path: &Path) -> Result<TopLevel, IqlebError> {
    let TextInput { reader, trip } = super::open_after_bom(path)?;
    ArraySplitter::new(reader, path.to_path_buf(), None, trip).classify_top_level()
}

#[inline]
fn is_json_whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

pub(super) type ElemStart = (usize, usize);

type NextElement<'a> = Result<Option<(&'a [u8], ElemStart)>, IqlebError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArrayFramingState {
    Start,
    AfterElem,
    AfterComma,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObjectFramingState {
    Start,
    AfterMember,
    AfterComma,
}

pub(super) struct ArraySplitter<R> {
    reader: R,
    path: PathBuf,
    buf: Vec<u8>,
    wrapper_key: Option<String>,
    trip: ExpansionTrip,
    started: bool,
    done: bool,
    line: usize,
    col: usize,
    elem_line: usize,
    elem_col: usize,
    record_idx: usize,
    member_key: Option<String>,
    discard: bool,
    array_state: ArrayFramingState,
    wrapper_active: bool,
    pub(super) wrapper_keys: KeyDigests,
}

impl<R: BufRead> ArraySplitter<R> {
    pub(super) fn new(
        reader: R,
        path: PathBuf,
        wrapper_key: Option<String>,
        trip: ExpansionTrip,
    ) -> Self {
        Self {
            reader,
            path,
            buf: Vec::new(),
            wrapper_key,
            trip,
            started: false,
            done: false,
            line: 1,
            col: 1,
            elem_line: 1,
            elem_col: 1,
            record_idx: 0,
            member_key: None,
            discard: false,
            array_state: ArrayFramingState::Start,
            wrapper_active: false,
            wrapper_keys: KeyDigests::new(),
        }
    }

    fn peek(&mut self) -> Result<Option<u8>, IqlebError> {
        match self.reader.fill_buf() {
            Ok(buf) => Ok(buf.first().copied()),
            Err(e) => Err(self.trip.promote(IqlebError::io(&self.path, e))),
        }
    }

    fn bump(&mut self) {
        if let Ok(buf) = self.reader.fill_buf() {
            if let Some(&b) = buf.first() {
                if b == b'\n' {
                    self.line += 1;
                    self.col = 1;
                } else {
                    self.col += 1;
                }
            }
        }
        self.reader.consume(1);
    }

    fn skip_json_whitespace(&mut self) -> Result<(), IqlebError> {
        loop {
            let step = absorb_run(
                &mut self.reader,
                None,
                &mut self.line,
                &mut self.col,
                usize::MAX,
                |filled| match filled.iter().position(|&b| !is_json_whitespace(b)) {
                    Some(i) => (i, true),
                    None => (filled.len(), false),
                },
            );
            match step {
                Ok(Absorbed::Continued) => {}
                Ok(_) => return Ok(()),
                Err(e) => return Err(self.trip.promote(IqlebError::io(&self.path, e))),
            }
        }
    }

    fn skip_member_colon(&mut self) -> Result<(), IqlebError> {
        self.skip_json_whitespace()?;
        if self.peek()? != Some(b':') {
            return Err(self.invalid(
                Detail::name("JSON"),
                Ours::JsonExpectedColon {
                    line: self.line,
                    col: self.col,
                },
            ));
        }
        self.bump();
        self.skip_json_whitespace()
    }

    fn trailing_utf8_error(&mut self) -> Result<Option<IqlebError>, IqlebError> {
        let mut head = Vec::with_capacity(4);
        while head.len() < 4 {
            let Some(b) = self.peek()? else { break };
            head.push(b);
            self.reader.consume(1);
        }
        Ok(super::encoding::invalid_utf8_in(
            &self.path, &head, self.line,
        ))
    }

    fn verify_root_eof(&mut self, root_is_object: bool) -> Result<(), IqlebError> {
        let root_end_line = self.line;
        self.skip_json_whitespace()?;
        if let Some(b) = self.peek()? {
            if root_is_object && b == b'{' && self.line > root_end_line {
                return Err(self.invalid(
                    Detail::name("JSON"),
                    Ours::LooksLikeJsonLines {
                        line: self.line,
                        col: self.col,
                        wrapper: self.wrapper_suffix(),
                    },
                ));
            }
            if b >= 0x80 {
                if let Some(error) = self.trailing_utf8_error()? {
                    return Err(error);
                }
            }
            return Err(self.damaged());
        }
        Ok(())
    }

    fn top_level_not_array(&mut self) -> IqlebError {
        let starts_value = match self.reader.fill_buf() {
            Ok(ahead) if !ahead.is_empty() => {
                let first = serde_json::Deserializer::from_slice(ahead)
                    .into_iter::<serde::de::IgnoredAny>()
                    .next();
                !matches!(first, Some(Err(error)) if !error.is_eof())
            }
            _ => true,
        };
        if starts_value {
            return self.invalid(
                Detail::ours(Ours::JsonArrayOfObjects),
                Ours::JsonTopLevelNotArray,
            );
        }
        if let Some(error) = self.undecodable_ahead().or_else(|| self.comment_ahead()) {
            return error;
        }
        IqlebError::InvalidData {
            path: self.path.display().to_string(),
            expected: Detail::ours(Ours::JsonArrayOfObjects),
            detail: Detail::ours(Ours::JsonMaybeDelimitedText {
                line: self.line,
                col: self.col,
                wrapper: self.wrapper_suffix(),
            }),
        }
    }

    fn wrapper_suffix(&self) -> String {
        match self
            .path
            .extension()
            .and_then(|extension| extension.to_str())
        {
            Some(extension) if Compression::from_path(&self.path).is_compressed() => {
                format!(".{extension}")
            }
            _ => String::new(),
        }
    }

    fn undecodable_ahead(&mut self) -> Option<IqlebError> {
        let ahead = self
            .reader
            .fill_buf()
            .ok()
            .filter(|a| a.first() >= Some(&0x80))?;
        let window = &ahead[..ahead.len().min(4)];
        super::encoding::invalid_utf8_at(&self.path, window, self.line, Some(0))
    }

    fn comment_ahead(&mut self) -> Option<IqlebError> {
        let block = match self.reader.fill_buf().ok()?.get(..2)? {
            b"//" => false,
            b"/*" => true,
            _ => return None,
        };
        let (line, col) = (self.line, self.col);
        let detail = Detail::ours(Ours::JsonComment { block, line, col });
        Some(invalid_json(&self.path, detail))
    }

    fn damaged(&mut self) -> IqlebError {
        let (line, col) = (self.line, self.col);
        self.syntax_error(Detail::ours(Ours::JsonDamaged { line, col }))
    }

    fn syntax_error(&mut self, detail: Detail) -> IqlebError {
        self.undecodable_ahead()
            .or_else(|| self.comment_ahead())
            .unwrap_or_else(|| invalid_json(&self.path, detail))
    }

    fn invalid(&mut self, expected: Detail, detail: Ours) -> IqlebError {
        if let Some(error) = self.undecodable_ahead() {
            return error;
        }
        if matches!(
            detail,
            Ours::JsonExpectedColon { .. } | Ours::JsonExpectedStringKey { .. }
        ) {
            if let Some(error) = self.comment_ahead() {
                return error;
            }
        }
        IqlebError::InvalidData {
            path: self.path.display().to_string(),
            expected,
            detail: Detail::ours(detail),
        }
    }

    fn finish_array(&mut self) -> NextElement<'_> {
        self.done = true;
        if self.wrapper_active {
            self.drain_wrapper_object()?;
        } else {
            self.verify_root_eof(false)?;
        }
        Ok(None)
    }

    pub(super) fn next_element(&mut self) -> NextElement<'_> {
        if self.done {
            return Ok(None);
        }
        if !self.started {
            self.skip_json_whitespace()?;
            match self.wrapper_key.take() {
                Some(key) => {
                    self.wrapper_active = true;
                    if let Err(e) = self.navigate_to_key(&key) {
                        self.done = true;
                        return Err(e);
                    }
                    self.started = true;
                }
                None => match self.peek()? {
                    Some(b'[') => {
                        self.bump();
                        self.started = true;
                    }
                    _ => {
                        self.done = true;
                        return Err(self.top_level_not_array());
                    }
                },
            }
        }

        loop {
            self.skip_json_whitespace()?;
            match self.array_state {
                state @ (ArrayFramingState::Start | ArrayFramingState::AfterComma) => match self
                    .peek()?
                {
                    None => {
                        self.done = true;
                        return Err(self.invalid(Detail::name("JSON"), Ours::JsonArrayNotClosed));
                    }
                    Some(b']') if state == ArrayFramingState::Start => {
                        self.bump();
                        return self.finish_array();
                    }
                    Some(b',' | b']') => {
                        self.done = true;
                        return Err(self.damaged());
                    }
                    Some(_) => {
                        self.record_idx += 1;
                        self.read_value()?;
                        self.array_state = ArrayFramingState::AfterElem;
                        return Ok(Some((&self.buf, (self.elem_line, self.elem_col))));
                    }
                },
                ArrayFramingState::AfterElem => match self.peek()? {
                    None => {
                        self.done = true;
                        return Err(self.invalid(Detail::name("JSON"), Ours::JsonArrayNotClosed));
                    }
                    Some(b',') => {
                        self.bump();
                        self.array_state = ArrayFramingState::AfterComma;
                    }
                    Some(b']') => {
                        self.bump();
                        return self.finish_array();
                    }
                    Some(_) => {
                        self.done = true;
                        return Err(self.damaged());
                    }
                },
            }
        }
    }
}
