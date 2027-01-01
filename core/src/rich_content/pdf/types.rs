use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfImportReport {
    pub document: Document,
    pub input_bytes: u64,
    pub pages: usize,
    pub vector_paints: Vec<(u32, u64)>,
    pub drawn_pages: Vec<u32>,
    pub ruled_table_pages: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct PdfInspection {
    pub pages: usize,
    pub positioned_text: usize,
    pub tables: usize,
    pub images: usize,
    pub image_fallback_pages: usize,
    pub text_preview: String,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "ts-export",
        ts(as = "Option<Vec<PdfTablePreview>>", optional)
    )]
    pub pdf_tables: Vec<PdfTablePreview>,
    #[serde(skip)]
    pub preview_blocks: Vec<PreviewBlock>,
    #[serde(skip)]
    pub preview_truncated: bool,
}

#[derive(Debug, Error)]
pub enum PdfReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("'{path}' cannot be imported as PDF ({code} at {stage}): {message}")]
    Refused {
        path: String,
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl PdfReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }
}
