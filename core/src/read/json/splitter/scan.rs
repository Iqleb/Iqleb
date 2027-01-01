use std::io::BufRead;

use super::super::value_type_of_first_byte;
use super::lists::{ObjectLists, OtherMembers};
use super::{ArrayFramingState, ArraySplitter, BadItem, ObjectFramingState, ObjectScan, TopLevel};
use crate::{Detail, IqlebError, Ours};

impl<R: BufRead> ArraySplitter<R> {
    pub(in crate::read::json) fn classify_top_level(&mut self) -> Result<TopLevel, IqlebError> {
        self.skip_json_whitespace()?;
        match self.peek()? {
            Some(b'{') => {
                self.bump();
                match self.scan_object_for_largest_array()? {
                    ObjectScan::Array(key, left_out) => Ok(TopLevel::Wrapped(key, left_out)),
                    ObjectScan::OnlyMixedArrays(key, BadItem { record, found }) => {
                        Err(IqlebError::InvalidData {
                            path: self.path.display().to_string(),
                            expected: Detail::ours(Ours::JsonArrayOfObjects),
                            detail: Detail::json_refused(format!(
                                "the array under key '{key}' holds {found} at record {record} rather than an object"
                            )),
                        })
                    }
                    ObjectScan::OnlyEmptyArrays => Err(IqlebError::EmptyInput {
                        path: self.path.display().to_string(),
                        detail: Detail::ours(Ours::JsonArrayHasNoRecords),
                    }),
                    ObjectScan::NoArray => Err(self.invalid(
                        Detail::ours(Ours::JsonArrayOfObjects),
                        Ours::JsonTopLevelObjectHasNoArray,
                    )),
                }
            }
            Some(b'[') => Ok(TopLevel::Array),
            None => Err(IqlebError::EmptyInput {
                path: self.path.display().to_string(),
                detail: Detail::None,
            }),
            _ => Err(self.top_level_not_array()),
        }
    }

    fn scan_object_for_largest_array(&mut self) -> Result<ObjectScan, IqlebError> {
        let mut lists = ObjectLists::default();
        let mut others = OtherMembers::default();
        let mut best_mixed: Option<(String, u64, BadItem)> = None;
        let mut best_bare: Option<(String, u64, BadItem)> = None;
        let mut empty_arrays = 0u32;
        let mut nonempty_arrays = 0u32;
        let mut state = ObjectFramingState::Start;
        loop {
            self.skip_json_whitespace()?;
            match state {
                ObjectFramingState::Start | ObjectFramingState::AfterComma => match self.peek()? {
                    None => {
                        return Err(self.invalid(Detail::name("JSON"), Ours::JsonObjectNotClosed))
                    }
                    Some(b'}') if state == ObjectFramingState::Start => {
                        self.bump();
                        break;
                    }
                    Some(b',' | b'}') => {
                        return Err(self.damaged());
                    }
                    Some(b'"') => {
                        let key = self.read_member_key()?;
                        self.skip_member_colon()?;
                        if let Some(b'[') = self.peek()? {
                            self.bump();
                            let (objects, bad) = self.count_object_elements()?;
                            if self.record_idx == 0 {
                                empty_arrays += 1;
                            } else {
                                nonempty_arrays += 1;
                            }
                            match bad {
                                None => lists.add(key, objects),
                                Some(bad) => {
                                    others.add(&key);
                                    let items = self.record_idx as u64;
                                    if objects > 0 {
                                        if best_mixed.as_ref().is_none_or(|(_, n, _)| objects > *n)
                                        {
                                            best_mixed = Some((key, objects, bad));
                                        }
                                    } else if best_bare.as_ref().is_none_or(|(_, n, _)| items > *n)
                                    {
                                        best_bare = Some((key, items, bad));
                                    }
                                }
                            }
                        } else {
                            if self.peek()? != Some(b'n') {
                                others.add(&key);
                            }
                            self.member_key = Some(key);
                            self.read_and_validate_value()?;
                            self.member_key = None;
                        }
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
                    None => {
                        return Err(self.invalid(Detail::name("JSON"), Ours::JsonObjectNotClosed))
                    }
                    Some(b',') => {
                        self.bump();
                        state = ObjectFramingState::AfterComma;
                    }
                    Some(b'}') => {
                        self.bump();
                        break;
                    }
                    Some(_) => {
                        return Err(self.damaged());
                    }
                },
            }
        }
        self.verify_root_eof(true)?;
        Ok(match (lists.largest(), best_mixed.or(best_bare)) {
            (Some((key, left_out)), _) => {
                ObjectScan::Array(key, left_out.into_iter().chain(others.note()).collect())
            }
            (None, Some((key, _, bad))) => ObjectScan::OnlyMixedArrays(key, bad),
            (None, None) if empty_arrays > 0 && nonempty_arrays == 0 => ObjectScan::OnlyEmptyArrays,
            (None, None) => ObjectScan::NoArray,
        })
    }

    fn count_object_elements(&mut self) -> Result<(u64, Option<BadItem>), IqlebError> {
        let mut objects = 0u64;
        let mut bad = None;
        self.record_idx = 0;
        let mut state = ArrayFramingState::Start;
        loop {
            self.skip_json_whitespace()?;
            match state {
                ArrayFramingState::Start | ArrayFramingState::AfterComma => match self.peek()? {
                    None => {
                        return Err(
                            self.invalid(Detail::name("JSON"), Ours::JsonNestedArrayNotClosed)
                        )
                    }
                    Some(b']') if state == ArrayFramingState::Start => {
                        self.bump();
                        return Ok((objects, bad));
                    }
                    Some(b',' | b']') => {
                        return Err(self.damaged());
                    }
                    Some(first) => {
                        self.record_idx += 1;
                        if first == b'{' {
                            objects += 1;
                        } else if bad.is_none() {
                            bad = Some(BadItem {
                                record: self.record_idx,
                                found: value_type_of_first_byte(first),
                            });
                        }
                        self.read_and_validate_value()?;
                        state = ArrayFramingState::AfterElem;
                    }
                },
                ArrayFramingState::AfterElem => match self.peek()? {
                    None => {
                        return Err(
                            self.invalid(Detail::name("JSON"), Ours::JsonNestedArrayNotClosed)
                        )
                    }
                    Some(b',') => {
                        self.bump();
                        state = ArrayFramingState::AfterComma;
                    }
                    Some(b']') => {
                        self.bump();
                        return Ok((objects, bad));
                    }
                    Some(_) => {
                        return Err(self.damaged());
                    }
                },
            }
        }
    }
}
