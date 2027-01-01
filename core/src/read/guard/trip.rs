use std::path::Path;
use std::sync::{Arc, OnceLock};

use super::human_bytes;
use crate::{Detail, IqlebError, Ours};

#[derive(Debug)]
struct Rejection {
    path: String,
    expanded: String,
    limit: String,
}

impl Rejection {
    fn to_error(&self) -> IqlebError {
        IqlebError::DecompressionBomb {
            path: self.path.clone(),
            expanded: self.expanded.clone(),
            limit: self.limit.clone(),
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct ExpansionTrip(
    Arc<OnceLock<Rejection>>,
    Arc<OnceLock<super::transcode::Fault>>,
    Arc<OnceLock<super::members::Trailing>>,
    Arc<OnceLock<super::decoder_limit::DecoderLimit>>,
    Arc<OnceLock<DecodeFailure>>,
);

#[derive(Debug)]
struct DecodeFailure {
    path: String,
    codec: &'static str,
    kind: std::io::ErrorKind,
    message: String,
    codec_fault: bool,
}

impl ExpansionTrip {
    pub(in crate::read) fn record(&self, fault: super::transcode::Fault) {
        let _ = self.1.set(fault);
    }

    pub(in crate::read) fn record_trailing(&self, trailing: super::members::Trailing) {
        let _ = self.2.set(trailing);
    }

    pub(in crate::read) fn record_decoder(&self, limit: super::decoder_limit::DecoderLimit) {
        let _ = self.3.set(limit);
    }

    pub(in crate::read) fn record_failure(
        &self,
        path: &Path,
        codec: &'static str,
        error: &std::io::Error,
    ) {
        let _ = self.4.set(DecodeFailure {
            path: path.display().to_string(),
            codec,
            kind: error.kind(),
            message: error.to_string(),
            codec_fault: error.raw_os_error().is_none(),
        });
    }

    pub(crate) fn raise(&self, path: &Path, decoded: u64, limit: u64) -> std::io::Error {
        let rejection = Rejection {
            path: path.display().to_string(),
            expanded: format!("over {}", human_bytes(decoded)),
            limit: human_bytes(limit),
        };
        let error = rejection.to_error();
        let _ = self.0.set(rejection);
        std::io::Error::new(std::io::ErrorKind::InvalidData, error)
    }

    pub(crate) fn promote(&self, err: IqlebError) -> IqlebError {
        match (self.0.get(), self.1.get(), self.2.get(), self.3.get()) {
            (Some(rejection), _, _, _) => rejection.to_error(),
            (None, Some(fault), _, _) => fault.to_error(),
            (None, None, Some(trailing), _) => trailing.to_error(),
            (None, None, None, Some(limit)) => limit.to_error(),
            (None, None, None, None) => match self.4.get() {
                Some(failure) if failure.codec_fault => IqlebError::InvalidData {
                    path: failure.path.clone(),
                    expected: Detail::name(format!("{} data", failure.codec)),
                    detail: Detail::ours(Ours::CompressedDataDamaged),
                },
                Some(failure) => IqlebError::Io {
                    path: failure.path.clone(),
                    source: std::io::Error::new(failure.kind, failure.message.clone()),
                },
                None => err,
            },
        }
    }

    #[cfg(test)]
    pub(crate) fn tripped(&self) -> bool {
        self.0.get().is_some()
    }
}
