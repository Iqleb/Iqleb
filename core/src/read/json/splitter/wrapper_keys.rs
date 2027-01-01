use std::io::BufRead;

use super::super::super::TextInput;
use super::super::errors::invalid_json;
use super::super::strict::serde_failure;
use super::super::{unpaired_surrogate, MAX_JSON_RECORD_BYTES};
use super::ArraySplitter;
use crate::{Detail, IqlebError, Ours};

impl<R: BufRead> ArraySplitter<R> {
    pub(super) fn read_member_key(&mut self) -> Result<String, IqlebError> {
        let key = self.read_key()?;
        if self.wrapper_keys.record(&key) || self.count_wrapper_key(&key)? < 2 {
            return Ok(key);
        }
        Err(self.syntax_error(Detail::json_refused(format!(
            "duplicate key '{key}' in wrapper object"
        ))))
    }

    fn count_wrapper_key(&self, target: &str) -> Result<u64, IqlebError> {
        let TextInput { reader, trip } = super::open_after_bom(&self.path)?;
        let mut scan = ArraySplitter::new(reader, self.path.clone(), None, trip);
        scan.skip_json_whitespace()?;
        scan.bump();
        let members = self.wrapper_keys.members();
        let mut found = 0;
        for index in 1..=members {
            scan.skip_json_whitespace()?;
            if scan.peek()? == Some(b',') {
                scan.bump();
            }
            found += u64::from(scan.read_key()? == target);
            if index < members {
                scan.skip_json_whitespace()?;
                scan.bump();
                scan.skip_value()?;
            }
        }
        Ok(found)
    }

    pub(super) fn read_key(&mut self) -> Result<String, IqlebError> {
        self.skip_json_whitespace()?;
        if self.peek()? != Some(b'"') {
            return Err(self.invalid(
                Detail::name("JSON"),
                Ours::JsonExpectedStringKey {
                    line: self.line,
                    col: self.col,
                },
            ));
        }
        self.read_value().map_err(|e| match &e {
            IqlebError::InvalidData {
                detail: Detail::Ours(ours),
                ..
            } if matches!(**ours, Ours::JsonRecordTooLarge { .. }) => {
                let limit = super::guard::human_bytes(MAX_JSON_RECORD_BYTES as u64);
                invalid_json(&self.path, Detail::ours(Ours::JsonKeyTooLarge { limit }))
            }
            _ => e,
        })?;
        serde_json::from_slice::<String>(&self.buf).map_err(|e| {
            if let Some(error) =
                super::encoding::invalid_utf8_in(&self.path, &self.buf, self.elem_line)
            {
                error
            } else if unpaired_surrogate(&self.buf, &e).is_some() {
                serde_failure(&self.path, &e, &self.buf, self.elem_line, self.elem_col)
            } else {
                self.invalid(
                    Detail::name("JSON"),
                    Ours::JsonInvalidObjectKey {
                        line: self.elem_line,
                        col: self.elem_col,
                    },
                )
            }
        })
    }
}
