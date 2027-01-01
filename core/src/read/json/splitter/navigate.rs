use std::io::BufRead;

use super::{ArraySplitter, ObjectFramingState};
use crate::{Detail, IqlebError, Ours};

impl<R: BufRead> ArraySplitter<R> {
    pub(super) fn navigate_to_key(&mut self, target: &str) -> Result<(), IqlebError> {
        self.skip_json_whitespace()?;
        match self.peek()? {
            Some(b'{') => self.bump(),
            _ => return Err(self.invalid(Detail::name("JSON"), Ours::JsonExpectedTopLevelObject)),
        }
        let mut state = ObjectFramingState::Start;
        loop {
            self.skip_json_whitespace()?;
            match state {
                ObjectFramingState::Start | ObjectFramingState::AfterComma => match self.peek()? {
                    Some(b',') => {
                        return Err(self.damaged());
                    }
                    Some(b'}') if state == ObjectFramingState::AfterComma => {
                        return Err(self.damaged());
                    }
                    None | Some(b'}') => {
                        return Err(
                            self.invalid(Detail::name("JSON"), Ours::JsonWrappedKeyNotFound)
                        );
                    }
                    Some(b'"') => {
                        let key = self.read_key()?;
                        self.skip_member_colon()?;
                        if key == target {
                            match self.peek()? {
                                Some(b'[') => {
                                    self.bump();
                                    return Ok(());
                                }
                                _ => {
                                    return Err(self.invalid(
                                        Detail::name("JSON"),
                                        Ours::JsonWrappedKeyNotArray,
                                    ))
                                }
                            }
                        }
                        self.skip_value()?;
                        state = ObjectFramingState::AfterMember;
                    }
                    Some(_) => {
                        return Err(self.invalid(
                            Detail::name("JSON"),
                            Ours::JsonExpectedStringKey {
                                line: self.line,
                                col: self.col,
                            },
                        ))
                    }
                },
                ObjectFramingState::AfterMember => match self.peek()? {
                    None | Some(b'}') => {
                        return Err(
                            self.invalid(Detail::name("JSON"), Ours::JsonWrappedKeyNotFound)
                        );
                    }
                    Some(b',') => {
                        self.bump();
                        state = ObjectFramingState::AfterComma;
                    }
                    Some(_) => {
                        return Err(self.damaged());
                    }
                },
            }
        }
    }

    pub(super) fn drain_wrapper_object(&mut self) -> Result<(), IqlebError> {
        loop {
            let available = match self.reader.fill_buf() {
                Ok(available) => available.len(),
                Err(e) => return Err(self.trip.promote(IqlebError::io(&self.path, e))),
            };
            if available == 0 {
                return Ok(());
            }
            self.reader.consume(available);
        }
    }
}
