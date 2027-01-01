use std::fmt;

use crate::IqlebError;

#[derive(Debug)]
pub enum FontError {
    Io(std::io::Error),
    Damaged(String),
    Refused(Refusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    pub message: String,
}

impl FontError {
    pub(super) fn damaged(reason: impl Into<String>) -> Self {
        Self::Damaged(reason.into())
    }

    pub(super) fn refused(code: &'static str, message: impl Into<String>) -> Self {
        Self::Refused(Refusal {
            code,
            message: message.into(),
        })
    }
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Damaged(reason) => write!(f, "the font is damaged: {reason}"),
            Self::Refused(refusal) => f.write_str(&refusal.message),
        }
    }
}

impl std::error::Error for FontError {}

impl From<std::io::Error> for FontError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl FontError {
    pub(crate) fn into_iqleb(self, input: &std::path::Path) -> IqlebError {
        match self {
            Self::Io(error) => IqlebError::io(input, error),
            Self::Damaged(_) => {
                IqlebError::read_ours(input, self.to_string(), crate::Detail::read_refused)
            }
            Self::Refused(refusal) => IqlebError::FontRefused {
                refusal: refusal.code,
                message: refusal.message,
            },
        }
    }
}
