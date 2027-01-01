use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    pub title: Option<String>,
    pub subject: Option<String>,
    pub authors: Vec<String>,
    pub keywords: Vec<String>,
    pub language: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub metadata: Metadata,
    pub media: BTreeMap<MediaId, EmbeddedMedia>,
    pub header_footers: BTreeMap<HeaderFooterId, HeaderFooter>,
    pub sections: Vec<DocumentSection>,
    pub pages: Vec<DocumentPage>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Document {
    pub fn validate(&self) -> Result<(), ModelValidationError> {
        validate_diagnostics(&self.diagnostics)?;
        for section in &self.sections {
            validate_document_blocks(&section.blocks, &self.media)?;
            validate_header_footer_set(&section.headers, &self.header_footers)?;
            validate_header_footer_set(&section.footers, &self.header_footers)?;
        }
        validate_document_pages(&self.pages, &self.media, &self.diagnostics)?;
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentSection {
    pub blocks: Vec<DocumentBlock>,
    pub headers: HeaderFooterSet,
    pub footers: HeaderFooterSet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentPage {
    pub number: u32,
    pub canvas: CanvasSize,
    pub rotation_degrees: u16,
    pub content: DocumentPageContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentPageContent {
    Semantic(Vec<PageElement>),
    ImageFallback(Image),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageElement {
    pub reading_order: u32,
    pub bounds: CanvasRect,
    pub content: PageElementContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageElementContent {
    Paragraph(Paragraph),
    Table(SimpleTable),
    Image(Image),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderFooterSet {
    pub default: Option<HeaderFooterId>,
    pub first_page: Option<HeaderFooterId>,
    pub even_page: Option<HeaderFooterId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderFooter {
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HeaderFooterId(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentBlock {
    Paragraph(Paragraph),
    Table(SimpleTable),
    Image(Image),
    PageBreak,
}
