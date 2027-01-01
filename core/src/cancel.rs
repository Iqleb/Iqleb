use std::path::Path;

use crate::document_security::CancellationToken;
use crate::IqlebError;

pub(crate) const DISCOVERY: &str = "discovery";
pub(crate) const PLANNING: &str = "planning";
pub(crate) const DECODE: &str = "decode";
pub(crate) const SQLITE_STEP: &str = "sqlite-step";
pub(crate) const TRANSFORM: &str = "transform";
pub(crate) const ENCODE: &str = "encode";
pub(crate) const VERIFY: &str = "verify";
pub(crate) const COMMIT: &str = "commit";
pub(crate) const ADMISSION: &str = "admission";

#[derive(Clone, Debug, Default)]
pub struct ConversionCancellation(CancellationToken);

impl ConversionCancellation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }

    pub(crate) fn token(&self) -> &CancellationToken {
        &self.0
    }

    pub(crate) fn checkpoint(&self, path: &Path, stage: &'static str) -> Result<(), IqlebError> {
        if self.0.is_cancelled() {
            return Err(cancelled(path, stage));
        }
        Ok(())
    }
}

pub(crate) fn cancelled(path: &Path, stage: &'static str) -> IqlebError {
    IqlebError::Cancelled {
        path: path.display().to_string(),
        stage,
    }
}

#[cfg(test)]
mod tests;
