use super::os_failure::{ends_with_out_of_descriptors, is_out_of_descriptors_text};
use super::IqlebError;
use crate::detail::Detail;

#[derive(Debug)]
pub(crate) struct OursText(&'static str);

impl std::fmt::Display for OursText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for OursText {}

pub(crate) fn ours_io(text: &'static str) -> std::io::Error {
    std::io::Error::other(OursText(text))
}

pub(crate) fn ours_text(error: &std::io::Error) -> Option<&'static str> {
    error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<OursText>())
        .map(|text| text.0)
}

impl IqlebError {
    pub(crate) fn read_ours(
        path: &std::path::Path,
        message: String,
        ours: impl FnOnce(String) -> Detail,
    ) -> Self {
        if ends_with_out_of_descriptors(&message) {
            return Self::read(path, message);
        }
        Self::read_detail(path, ours(message))
    }

    pub(crate) fn write_ours_message(
        path: &std::path::Path,
        message: String,
        ours: impl FnOnce(String) -> Detail,
    ) -> Self {
        if is_out_of_descriptors_text(&message) {
            return Self::write_foreign(path, message);
        }
        IqlebError::WriteFailed {
            path: path.display().to_string(),
            detail: ours(message),
        }
    }
}
