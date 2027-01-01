use super::parse_delimiter;
use serde::Serialize;
use std::fmt;

use crate::{IqlebError, OutputDelimiterProblem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LineEnding {
    #[default]
    Lf,
    Crlf,
}

impl fmt::Display for LineEnding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LineEnding::Lf => f.write_str("lf"),
            LineEnding::Crlf => f.write_str("crlf"),
        }
    }
}

impl std::str::FromStr for LineEnding {
    type Err = IqlebError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.eq_ignore_ascii_case("lf") {
            Ok(LineEnding::Lf)
        } else if s.eq_ignore_ascii_case("crlf") {
            Ok(LineEnding::Crlf)
        } else {
            Err(IqlebError::InvalidLineEnding {
                given: s.to_string(),
            })
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelimitedOutputOptions {
    pub delimiter: Option<u8>,
    pub header: bool,
    pub line_ending: LineEnding,
}

impl Default for DelimitedOutputOptions {
    fn default() -> Self {
        Self {
            delimiter: None,
            header: true,
            line_ending: LineEnding::Lf,
        }
    }
}

pub fn validate_output_delimiter(byte: u8) -> Result<(), IqlebError> {
    if byte == b'"' || (byte.is_ascii_control() && byte != b'\t') {
        return Err(IqlebError::InvalidOutputDelimiter {
            delimiter: (byte as char).escape_default().to_string(),
            problem: OutputDelimiterProblem::Forbidden,
        });
    }
    Ok(())
}

pub fn parse_output_delimiter(raw: &str) -> Result<u8, IqlebError> {
    let byte = parse_delimiter(raw).ok_or_else(|| IqlebError::InvalidOutputDelimiter {
        delimiter: raw.to_string(),
        problem: OutputDelimiterProblem::NotOneByte,
    })?;
    validate_output_delimiter(byte).map_err(|_| IqlebError::InvalidOutputDelimiter {
        delimiter: raw.to_string(),
        problem: OutputDelimiterProblem::Forbidden,
    })?;
    Ok(byte)
}
