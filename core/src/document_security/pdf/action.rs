use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PdfActionKind {
    Launch,
    GoToRemote,
    SubmitForm,
    ImportData,
    JavaScript,
    ExternalFile,
}

impl PdfActionKind {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Launch => "Launch",
            Self::GoToRemote => "GoToR",
            Self::SubmitForm => "SubmitForm",
            Self::ImportData => "ImportData",
            Self::JavaScript => "JavaScript",
            Self::ExternalFile => "external file specification",
        }
    }

    pub(super) const fn safety_code(self) -> SafetyCode {
        match self {
            Self::Launch | Self::JavaScript => SafetyCode::ActiveContent,
            Self::GoToRemote | Self::SubmitForm | Self::ImportData | Self::ExternalFile => {
                SafetyCode::ExternalResource
            }
        }
    }
}
