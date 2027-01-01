mod docx;
mod epub;
mod epub_write;
mod html;
mod html_write;
mod mail;
mod markdown;
mod markup;
mod pdf;
mod rtf;
mod text;

pub(crate) use docx::DocxReason;
pub(crate) use epub::EpubReason;
pub(crate) use epub_write::EpubWriteReason;
pub(crate) use html::HtmlReason;
pub(crate) use html_write::HtmlWriteReason;
pub(crate) use mail::MailReason;
pub(crate) use markdown::MarkdownReason;
pub(crate) use markup::MarkupReason;
pub(crate) use pdf::PdfReason;
pub(crate) use rtf::RtfReason;
pub(crate) use text::TextReason;

macro_rules! reason_ids {
    ($name:ident { $($variant:ident = $id:literal,)* }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum $name {
            $($variant,)*
        }

        impl $name {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$variant,)*];

            pub(crate) fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => $id,)*
                }
            }

            pub(crate) fn reason(self) -> crate::rich_content::DiagnosticReason {
                crate::rich_content::DiagnosticReason::new(self.id())
            }
        }
    };
}

pub(super) use reason_ids;

pub fn diagnostic_reason_ids() -> Vec<&'static str> {
    TextReason::ALL
        .iter()
        .map(|reason| reason.id())
        .chain(MarkdownReason::ALL.iter().map(|reason| reason.id()))
        .chain(MarkupReason::ALL.iter().map(|reason| reason.id()))
        .chain(DocxReason::ALL.iter().map(|reason| reason.id()))
        .chain(HtmlReason::ALL.iter().map(|reason| reason.id()))
        .chain(HtmlWriteReason::ALL.iter().map(|reason| reason.id()))
        .chain(EpubWriteReason::ALL.iter().map(|reason| reason.id()))
        .chain(MailReason::ALL.iter().map(|reason| reason.id()))
        .chain(PdfReason::ALL.iter().map(|reason| reason.id()))
        .chain(EpubReason::ALL.iter().map(|reason| reason.id()))
        .chain(RtfReason::ALL.iter().map(|reason| reason.id()))
        .collect()
}
