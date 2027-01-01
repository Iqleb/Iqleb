use std::fmt;

use crate::IqlebError;

#[derive(Debug)]
pub enum ModelError {
    Io(std::io::Error),
    Damaged(String),
    Refused(Refusal),
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    pub message: String,
}

impl ModelError {
    pub(super) fn damaged(reason: impl Into<String>) -> Self {
        Self::Damaged(reason.into())
    }

    pub(super) fn refused(code: &'static str, message: impl Into<String>) -> Self {
        Self::Refused(Refusal {
            code,
            message: message.into(),
        })
    }

    pub fn refusal_code(&self) -> Option<&'static str> {
        match self {
            Self::Refused(refusal) => Some(refusal.code),
            _ => None,
        }
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Damaged(reason) => write!(f, "the model is damaged: {reason}"),
            Self::Refused(refusal) => f.write_str(&refusal.message),
            Self::Cancelled => f.write_str("the conversion was cancelled"),
        }
    }
}

impl std::error::Error for ModelError {}

impl From<std::io::Error> for ModelError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl ModelError {
    pub(crate) fn into_iqleb(self, path: &std::path::Path, stage: &'static str) -> IqlebError {
        match self {
            Self::Io(error) => IqlebError::io(path, error),
            Self::Damaged(_) => {
                IqlebError::read_ours(path, self.to_string(), crate::Detail::read_refused)
            }
            Self::Refused(refusal) => IqlebError::ModelRefused {
                refusal: refusal.code,
                message: refusal.message,
            },
            Self::Cancelled => crate::cancel::cancelled(path, stage),
        }
    }
}
