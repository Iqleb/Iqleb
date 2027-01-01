use super::*;

#[derive(Clone)]
pub(in crate::rich_content::pdf) enum ImageOmission {
    Stored(String),
    Unfiltered,
    SoftMask,
    ColourKeyMask,
    StencilMask,
    SoftMaskInData,
    Decode(String),
    InvalidStage(String),
}

impl ImageOmission {
    pub(in crate::rich_content::pdf) fn phrase(&self) -> String {
        match self {
            Self::Stored(filters) => {
                format!("is stored with {filters}, not as a JPEG image in the bounded PDF-1 subset")
            }
            Self::Unfiltered => {
                "is stored with no filter, not as a JPEG image in the bounded PDF-1 subset"
                    .to_owned()
            }
            Self::SoftMask => {
                "has a /SMask soft mask that makes parts of it transparent".to_owned()
            }
            Self::ColourKeyMask => {
                "has a /Mask colour-key array that makes parts of it transparent".to_owned()
            }
            Self::StencilMask => {
                "has a /Mask stencil mask that makes parts of it transparent".to_owned()
            }
            Self::SoftMaskInData => {
                "has a non-zero /SMaskInData that makes parts of it transparent".to_owned()
            }
            Self::Decode(decode) => {
                format!("has the non-default /Decode array {decode} that remaps its colours")
            }
            Self::InvalidStage(filter) => {
                format!("has an invalid {filter} stage before its JPEG data")
            }
        }
    }

    pub(super) fn reason(&self, form: Option<&str>) -> DiagnosticReason {
        let (plain, inside) = match self {
            Self::Stored(_) => (
                PdfReason::XObjectOmittedStored,
                PdfReason::FormImageOmittedStored,
            ),
            Self::Unfiltered => (
                PdfReason::XObjectOmittedUnfiltered,
                PdfReason::FormImageOmittedUnfiltered,
            ),
            Self::SoftMask => (
                PdfReason::XObjectOmittedSoftMask,
                PdfReason::FormImageOmittedSoftMask,
            ),
            Self::ColourKeyMask => (
                PdfReason::XObjectOmittedColourKeyMask,
                PdfReason::FormImageOmittedColourKeyMask,
            ),
            Self::StencilMask => (
                PdfReason::XObjectOmittedStencilMask,
                PdfReason::FormImageOmittedStencilMask,
            ),
            Self::SoftMaskInData => (
                PdfReason::XObjectOmittedSoftMaskInData,
                PdfReason::FormImageOmittedSoftMaskInData,
            ),
            Self::Decode(_) => (
                PdfReason::XObjectOmittedDecode,
                PdfReason::FormImageOmittedDecode,
            ),
            Self::InvalidStage(_) => (
                PdfReason::XObjectOmittedInvalidStage,
                PdfReason::FormImageOmittedInvalidStage,
            ),
        };
        let reason = match form {
            Some(form) => inside.reason().with("form", form),
            None => plain.reason(),
        };
        match self {
            Self::Stored(filters) => reason.with("filters", filters.as_str()),
            Self::Decode(decode) => reason.with("decode", decode.as_str()),
            Self::InvalidStage(filter) => reason.with("filter", filter.as_str()),
            _ => reason,
        }
    }
}
