// Rich content representations and adapters.

mod bidi;
mod diagnostics;
mod docx;
mod docx_write;
mod epub;
mod epub_write;
mod fb2;
mod html;
mod html_write;
mod mail;
mod markdown;
mod markdown_verify;
mod markup;
mod model;
mod notebook;
mod odp;
mod odt;
mod odt_write;
mod pdf;
mod pdf_drawings;
mod pdf_tables;
mod pdf_to_docx;
mod pdf_to_html;
mod pdf_to_markdown;
mod pdf_to_pptx;
mod photo_details;
mod plain_text;
mod plain_text_read;
mod plist_extract;
mod pptx;
mod pptx_write;
mod preview;
mod reasons;
mod resource_fork;
mod rtf;
mod rtfd;
mod symbol_fonts;
mod table_copies;
mod text_clipping;

pub(crate) use diagnostics::{
    drop_xml_invalid, is_xml_character, loss_kinds, normalize_carriage_returns, DroppedCharacter,
    DroppedPosition,
};
pub use diagnostics::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticReason,
    DiagnosticSeverity, DiagnosticValidationError, FidelityImpact, ReasonParam,
};
unstable_use!(diagnostics::emit_diagnostic_reasons);
pub use docx::DocxInspection;
unstable_use!(docx::{
    read_docx, read_docx_for_text, summarize_document, DocxImportReport, DocxReadError,
});
pub(crate) use docx::{inspect_docx, summarize_with_roles};
pub(crate) use docx_write::write_docx_on_existing;
unstable_use!(docx_write::{verify_docx_structure, write_docx, DocxWriteError, DocxWriteReport});
unstable_use!(epub::{read_epub, EpubImportReport, EpubReadError});
unstable_use!(epub_write::{
    write_epub, EpubWriteError, EpubWriteReport, MAX_EPUB_CHAPTERS, MAX_EPUB_CHAPTER_BYTES,
    MAX_EPUB_IMAGE_BYTES,
});
unstable_use!(fb2::{read_fb2, Fb2ImportReport, Fb2ReadError});
unstable_use!(html::{
    read_html_bytes, read_html_file, HtmlFileReadError, HtmlImportReport, HtmlReadError,
    MAX_HTML_INPUT_BYTES,
});
pub(crate) use html::{read_tables as read_html_tables, HtmlTable, HtmlTables};
unstable_use!(html_write::{
    write_html, HtmlWriteError, HtmlWriteReport, MAX_HTML_IMAGES_TOTAL_BYTES, MAX_HTML_IMAGE_BYTES,
});
unstable_use!(mail::{
    read_mail_bytes, read_mailbox_message, MailFileReadError, MailImportReport, MailKind,
    MailReadError,
});
pub(crate) use mail::{mailbox_message_count, read_mail_file, MAX_MAIL_MESSAGES};
pub(crate) use markdown::write_plain_text_markdown;
unstable_use!(markdown::{
    read_markdown, read_markdown_bytes, read_markdown_file, write_markdown, MarkdownFileReadError,
    MarkdownImportReport, MarkdownReadError, MarkdownWriteError, MarkdownWriteReport,
    PAGE_BREAK_MARKER,
});
pub(crate) use markdown::MAX_MARKDOWN_INPUT_BYTES;
unstable_use!(markdown_verify::{verify_markdown_structure, MarkdownVerifyError});
pub(crate) use markup::read_markup_file;
unstable_use!(markup::{
    read_markup, read_markup_bytes, MarkupImportReport, MarkupReadError, MarkupSyntax,
    MAX_MARKUP_INPUT_BYTES,
});
pub(crate) use markup::MarkupFileReadError;
pub(crate) use photo_details::remove_photo_details;
unstable_use!(model::{
    AutoFit, BitmapFill, BitmapMode, BitmapTile, Bullet, CanvasRect, CanvasSize, CellBorders,
    CellSpan, Document, DocumentBlock, DocumentPage, DocumentPageContent, DocumentSection,
    EmbeddedMedia, GradientFill, GradientFocus, GradientPathKind, GradientShape, GradientStop,
    HatchFill, HeaderFooter, HeaderFooterId, HeaderFooterSet, HeadingLevel, Image, InlineImage,
    Link, ListItem, MediaId, Metadata, ModelValidationError, ObjectContent, ObjectDetail,
    ObjectFrame, PageElement, PageElementContent, Paragraph, ParagraphAlignment, ParagraphSpacing,
    ParagraphStyle, PathCommand, PathPoint, PictureCrop, Presentation, PresetGeometry, RgbColor,
    Run, RunDetail, ShapeContent, ShapeFill, ShapeGeometry, ShapePath, ShapeStroke,
    SimpleTable, Slide, SlideElement, SlideLayout, SlideLayoutRef, SlideMaster,
    SlideObject, SlideParagraph, Spacing, TabAlignment, TabStop, TableCell, TableDetail, TableRow,
    TextAnchor, TextBody, TextDirection, TextInsets, TextStyle, Theme, UnsupportedKind,
    UnsupportedObject, FULL_TURN_60000THS, MAX_BASELINE_THOUSANDTHS, MAX_BITMAP_PIXELS,
    MAX_GRADIENT_STOPS, MAX_HATCH_SPACING_EMU, MAX_PATH_COMMANDS, MAX_PATH_COORDINATE,
    MAX_PATH_EXTENT, MAX_PATH_POINTS, MAX_SPACING_PERCENT_THOUSANDTHS, MAX_SPACING_POINT_HUNDREDTHS,
    MAX_TABLE_BORDER_EMU, MAX_TABLE_EXTENT_EMU, MAX_TABLE_SPANS, MAX_TAB_POSITION_EMU,
    MAX_TAB_STOPS, MAX_TEXT_INSET_EMU, MAX_TILE_EXTENT_EMU, MIN_HATCH_SPACING_EMU,
    MIN_TILE_EXTENT_EMU,
});
pub(crate) use model::{FULL_CROP_THOUSANDTHS, FULL_GRADIENT_THOUSANDTHS};
unstable_use!(notebook::{read_notebook, NotebookImportReport, NotebookReadError});
pub(crate) use odp::read_odp_with_control;
unstable_use!(odp::{inspect_odp, read_odp, OdpImportReport, OdpReadError});
unstable_use!(odt::{read_odt, OdtImportReport, OdtReadError});
unstable_use!(odt_write::{
    write_odt, OdtWriteError, OdtWriteReport, MAX_ODT_CONTENT_BYTES, MAX_ODT_MASTER_PAGES,
});
pub use pdf::PdfInspection;
unstable_use!(pdf::{inspect_pdf, read_pdf, PdfImportReport, PdfReadError});
pub(crate) use pdf_tables::extract_pdf_tables;
pub use pdf_tables::PdfTablePreview;
unstable_use!(pdf_tables::{
    LowConfidence, PdfTable, TableConfidence, MAX_PREVIEW_TABLES, MAX_PREVIEW_TABLE_CELL_CHARS,
    MAX_PREVIEW_TABLE_COLUMNS, MAX_PREVIEW_TABLE_ROWS, MAX_TABLES, MAX_TABLE_COLUMNS,
});
pub(crate) use pdf_tables::{PdfTables, PdfTablesError};
unstable_use!(pdf_to_docx::{
    pdf_to_docx, pdf_to_docx_with_progress, PdfToDocxError,
    PdfToDocxFidelity, PdfToDocxProgress, PdfToDocxReport, PdfToDocxStage,
});
pub(crate) use pdf_to_docx::{pdf_to_docx_on_existing, read_pdf_for_plain_text};
pub(crate) use pdf_to_html::{read_pdf_for_epub, read_pdf_for_html};
pub(crate) use pdf_to_markdown::read_pdf_for_markdown;
pub(crate) use pdf_to_pptx::{read_pdf_for_pptx, PdfPptxImport};
unstable_use!(plain_text::{write_plain_text, PlainTextWriteError, PlainTextWriteReport});
pub(crate) use plain_text_read::read_plain_text_file;
pub(crate) use pptx::{read_pptx_with_control, INHERITED_SHAPES};
pub use pptx::{PresentationInspection, UnsupportedObjectCount};
unstable_use!(pptx::{inspect_pptx, read_pptx, PptxImportReport, PptxReadError});
unstable_use!(pptx_write::{write_pptx, PptxWriteError, PptxWriteReport, MAX_PPTX_WRITE_SLIDES});
pub(crate) use pptx_write::{write_pptx_with_control, PptxWriteLimits};
pub use preview::{PreviewBlock, PreviewBlockKind};
unstable_use!(preview::{
    document_preview_cut, PreviewRole, MAX_PREVIEW_BLOCKS, MAX_PREVIEW_CHARS,
});
unstable_use!(reasons::diagnostic_reason_ids);
unstable_use!(rtf::{
    read_rtf_bytes, RtfFileReadError, RtfImportReport, RtfReadError, MAX_RTF_INPUT_BYTES,
});
pub(crate) use rtf::read_rtf_file;
pub(crate) use rtfd::{bundle_content_bytes, read_rtfd_bundle, RtfdReadError};
unstable_use!(rtfd::{read_rtfd_entries, MAX_RTFD_ATTACHMENT_BYTES, MAX_RTFD_ENTRIES, MAX_RTFD_TOTAL_BYTES, MAX_RTFD_TXT_BYTES});
#[cfg(feature = "fuzzing")]
pub(crate) use plist_extract::is_xml_plist_prefix;
pub(crate) use text_clipping::{read_text_clipping_file, TextClippingReadError};
unstable_use!(text_clipping::{
    read_text_clipping_bytes, read_text_clipping_resource_fork, MAX_TEXT_CLIPPING_BYTES,
});
