use super::*;

#[derive(Clone)]
pub(in crate::rich_content::pdf) enum PageWarning {
    Dropped(char),
    Repaired,
    ImageOnly,
    ColumnOrder,
    ImageOmitted(ImageOmission),
    FormImageOmitted(String, ImageOmission),
}

impl PageWarning {
    pub(super) fn construct(&self) -> String {
        match self {
            Self::Dropped(character) => dropped_character(*character, 0).construct(),
            Self::Repaired => "annotation text".to_owned(),
            Self::ImageOnly => "image-only page".to_owned(),
            Self::ColumnOrder => "column reading order".to_owned(),
            Self::ImageOmitted(_) => "painted XObject".to_owned(),
            Self::FormImageOmitted(..) => "Form XObject image".to_owned(),
        }
    }

    pub(super) fn diagnostic(
        &self,
        page: u32,
        count: u64,
        pages: u64,
    ) -> Result<Diagnostic, SafetyError> {
        let (action, impact, message, reason) = match self {
            Self::Dropped(character) => {
                let dropped = dropped_character(*character, count);
                let position = if pages == 1 {
                    DroppedPosition::ThisPage
                } else {
                    DroppedPosition::Pages { pages, page }
                };
                (
                    dropped.action(),
                    dropped.fidelity_impact(),
                    dropped.message(&position),
                    dropped.reason(&position),
                )
            }
            Self::Repaired => {
                let message = if pages == 1 {
                    let noun = if count == 1 { "value" } else { "values" };
                    format!(
                        "{count} PDF annotation text {noun} on this page contained bytes or UTF-16 that PDF text strings cannot decode; U+FFFD stands in for each."
                    )
                } else {
                    format!(
                        "{count} PDF annotation text values on {pages} pages, the first on page {page}, contained bytes or UTF-16 that PDF text strings cannot decode; U+FFFD stands in for each."
                    )
                };
                let reason = if pages == 1 {
                    PdfReason::AnnotationTextRepairedOnPage
                        .reason()
                        .with("count", count)
                } else {
                    PdfReason::AnnotationTextRepairedOnPages
                        .reason()
                        .with("count", count)
                        .with("pages", pages)
                        .with("page", page)
                };
                (
                    DiagnosticAction::Substituted,
                    FidelityImpact::Minor,
                    message,
                    reason,
                )
            }
            Self::ImageOnly => {
                let message = if count == 1 {
                    "This image-only PDF page was preserved as a non-editable image fallback."
                        .to_owned()
                } else {
                    format!(
                        "{count} image-only PDF pages, the first page {page}, were preserved as non-editable image fallbacks."
                    )
                };
                (
                    DiagnosticAction::Rasterized,
                    FidelityImpact::NonEditableFallback,
                    message,
                    PdfReason::ImageOnlyPagePreserved
                        .reason()
                        .with("count", count)
                        .with("page", page),
                )
            }
            Self::ColumnOrder => (
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "PDF text laid out in columns was read down the left column first, then the next; the order is a guess from the layout.".to_owned(),
                PdfReason::ColumnReadingOrder.reason(),
            ),
            Self::ImageOmitted(omission) | Self::FormImageOmitted(_, omission) => {
                let form = match self {
                    Self::FormImageOmitted(form, _) => Some(form.as_str()),
                    _ => None,
                };
                let (subject, inside) = match form {
                    Some(form) => (
                        "PDF images inside Form XObjects",
                        format!(" inside Form XObject {form}"),
                    ),
                    None => ("PDF XObjects", String::new()),
                };
                let message = if count == 1 {
                    let phrase = omission.phrase();
                    match form {
                        Some(form) => format!(
                            "This PDF image inside Form XObject {form} {phrase} and was omitted."
                        ),
                        None => format!("This PDF XObject {phrase} and was omitted."),
                    }
                } else if pages == 1 {
                    format!(
                        "{count} {subject} on this page{inside} are not JPEG images in the bounded PDF-1 subset and were omitted."
                    )
                } else {
                    format!(
                        "{count} {subject} on {pages} pages, the first on page {page}{inside}, are not JPEG images in the bounded PDF-1 subset and were omitted."
                    )
                };
                let reason = if count == 1 {
                    omission.reason(form)
                } else {
                    let id = match (form.is_some(), pages == 1) {
                        (false, true) => PdfReason::XObjectsOmittedOnPage,
                        (false, false) => PdfReason::XObjectsOmittedOnPages,
                        (true, true) => PdfReason::FormImagesOmittedOnPage,
                        (true, false) => PdfReason::FormImagesOmittedOnPages,
                    };
                    let reason = id.reason().with("count", count);
                    let reason = if pages == 1 {
                        reason
                    } else {
                        reason.with("pages", pages).with("page", page)
                    };
                    match form {
                        Some(form) => reason.with("form", form),
                        None => reason,
                    }
                };
                (
                    DiagnosticAction::Omitted,
                    FidelityImpact::PartialContent,
                    message,
                    reason,
                )
            }
        };
        let located = (!matches!(self, Self::ImageOnly) || count == 1).then_some(page);
        diagnostic(located, &self.construct(), action, impact, &message, reason)
    }
}

pub(super) fn dropped_character(character: char, count: u64) -> DroppedCharacter {
    DroppedCharacter {
        character,
        count: count as usize,
        first_offset: 0,
    }
}
