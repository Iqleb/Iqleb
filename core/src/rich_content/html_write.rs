use std::fmt::Write;

use thiserror::Error;

use self::text::{base64, collapse_whitespace, escape_attribute, safe_language};
pub(super) use self::xhtml::{
    write_xhtml_book, BookImage, XhtmlBook, XhtmlChapter, XhtmlError, XhtmlLimits,
};
use self::xhtml::{NavHeading, Xhtml};
use super::html::LIST_FORMATS;
use super::model::strip_link_scheme;
use super::odt::format_number;
use super::reasons::{EpubWriteReason, HtmlWriteReason};
use super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity, Document,
    DocumentBlock, FidelityImpact, HeadingLevel, Image, Link, ListItem, Paragraph,
    ParagraphAlignment, Run, SimpleTable, TableRow, TextDirection,
};

pub const MAX_HTML_OUTPUT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_HTML_IMAGE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_HTML_IMAGES_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const MAX_LINK_BYTES: usize = 2_048;
const MAX_TITLE_CHARS: usize = 200;
const EPUB_IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const EMBEDDED_IMAGE_TYPES: [&str; 5] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/bmp",
];

const STYLESHEET: &str = "\
:root{color-scheme:light dark}\
body{font-family:system-ui,sans-serif;line-height:1.6;max-width:48rem;margin:2rem auto;padding:0 1rem}\
h1,h2,h3,h4,h5,h6{line-height:1.25}\
p,li{white-space:pre-wrap}\
p{margin:0 0 1em}\
table{border-collapse:collapse;margin:0 0 1em}\
td,th{border:1px solid currentColor;padding:.25rem .5rem;vertical-align:top}th{text-align:start}\
code{font-family:ui-monospace,monospace;border:1px solid currentColor;border-radius:.2em;padding:0 .2em}\
pre{margin:0 0 1em;overflow-x:auto}\
pre code{border:0;padding:0}\
img{max-width:100%;height:auto}\
hr.page-break{border:0;border-top:2px dashed currentColor;margin:2rem 0}\
.center{text-align:center}\
.end{text-align:end}\
.justify{text-align:justify}\
.note{font-style:italic}";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlWriteReport {
    pub html: String,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum HtmlWriteError {
    #[error("HTML serialization rejected the document model: {0:?}")]
    InvalidDocument(super::ModelValidationError),
    #[error("HTML output exceeded the {limit}-byte limit")]
    OutputTooLarge { limit: usize },
}

impl HtmlWriteError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InvalidDocument(_) => "invalid-document",
            Self::OutputTooLarge { .. } => "limit-exceeded",
        }
    }
}

#[derive(Default)]
struct Omissions {
    images: usize,
    empty_images: usize,
    damaged_images: usize,
    inline_images: usize,
    image_transforms: usize,
    links: usize,
    controls: usize,
    text_styles: usize,
    list_markers: usize,
}

struct OpenList {
    format: Option<&'static str>,
    level: u8,
    next: u32,
}

struct HtmlWriter<'a> {
    document: &'a Document,
    body: String,
    omissions: Omissions,
    embedded_bytes: usize,
    lists: Vec<OpenList>,
    xhtml: Option<Xhtml>,
}

impl<'a> HtmlWriter<'a> {
    fn new(document: &'a Document, xhtml: Option<Xhtml>) -> Self {
        Self {
            document,
            body: String::new(),
            omissions: Omissions::default(),
            embedded_bytes: 0,
            lists: Vec::new(),
            xhtml,
        }
    }

    fn void(&self) -> &'static str {
        if self.xhtml.is_some() {
            "/>"
        } else {
            ">"
        }
    }

    fn target(&self) -> &'static str {
        if self.xhtml.is_some() {
            "EPUB"
        } else {
            "HTML"
        }
    }

    fn image_types(&self) -> &'static [&'static str] {
        if self.xhtml.is_some() {
            &EPUB_IMAGE_TYPES
        } else {
            &EMBEDDED_IMAGE_TYPES
        }
    }
}

pub fn write_html(
    document: &Document,
    fallback_title: &str,
) -> Result<HtmlWriteReport, HtmlWriteError> {
    document
        .validate()
        .map_err(HtmlWriteError::InvalidDocument)?;
    let mut writer = HtmlWriter::new(document, None);
    for section in &document.sections {
        for block in &section.blocks {
            writer.write_block(block);
            writer.check_size()?;
        }
    }
    writer.close_lists();
    let head = writer.head(fallback_title);
    let diagnostics = writer.diagnostics();
    let html = format!("{head}<body>\n{}</body>\n</html>\n", writer.body);
    if html.len() > MAX_HTML_OUTPUT_BYTES {
        return Err(HtmlWriteError::OutputTooLarge {
            limit: MAX_HTML_OUTPUT_BYTES,
        });
    }
    Ok(HtmlWriteReport { html, diagnostics })
}

impl HtmlWriter<'_> {
    fn check_size(&self) -> Result<(), HtmlWriteError> {
        if self.body.len() > MAX_HTML_OUTPUT_BYTES {
            return Err(HtmlWriteError::OutputTooLarge {
                limit: MAX_HTML_OUTPUT_BYTES,
            });
        }
        Ok(())
    }

    fn write_block(&mut self, block: &DocumentBlock) {
        match block {
            DocumentBlock::Paragraph(paragraph) => match &paragraph.list {
                Some(item) => self.write_list_item(paragraph, item),
                None => {
                    self.close_lists();
                    self.write_paragraph(paragraph);
                }
            },
            DocumentBlock::Table(table) => {
                if table.list_level.is_none() || self.lists.is_empty() {
                    self.close_lists();
                }
                self.write_table(table);
            }
            DocumentBlock::Image(image) => {
                self.close_lists();
                self.write_image(image);
            }
            DocumentBlock::PageBreak => {
                self.close_lists();
                let void = self.void();
                let _ = writeln!(self.body, "<hr class=\"page-break\"{void}");
            }
        }
    }

    fn write_paragraph(&mut self, paragraph: &Paragraph) {
        let inline = self.inline(paragraph);
        if inline.is_empty() {
            return;
        }
        let mut attributes = paragraph_attributes(paragraph);
        let tag = match paragraph.style.heading {
            Some(level) => {
                attributes.push_str(&self.heading_anchor(paragraph, level));
                heading_tag(level)
            }
            None if paragraph.style.code_block_language().is_some() => "pre",
            None => "p",
        };
        let _ = writeln!(self.body, "<{tag}{attributes}>{inline}</{tag}>");
    }

    fn heading_anchor(&mut self, paragraph: &Paragraph, level: HeadingLevel) -> String {
        let offset = self.body.len();
        let text: String = paragraph.runs.iter().map(|run| run.text.as_str()).collect();
        let (text, _) = text::remove_controls(&collapse_whitespace(&text));
        let Some(xhtml) = self.xhtml.as_mut() else {
            return String::new();
        };
        let id = xhtml.next_heading_id();
        xhtml.headings.push(NavHeading {
            level: heading_depth(level),
            id: id.clone(),
            text,
            offset,
        });
        format!(" id=\"{id}\"")
    }

    fn write_list_item(&mut self, paragraph: &Paragraph, item: &ListItem) {
        let format = item.number.map(|number| {
            let held = held_format(number, &item.marker);
            self.omissions.list_markers += usize::from(held.is_none());
            held.unwrap_or("1")
        });
        while self.lists.last().is_some_and(|open| {
            open.level > item.level || (open.level == item.level && open.format != format)
        }) {
            self.close_list();
        }
        let attributes = paragraph_attributes(paragraph);
        let mut value = String::new();
        match self.lists.last_mut() {
            Some(open) if open.level == item.level => {
                self.body.push_str("</li>\n");
                if let Some(number) = item.number.filter(|number| *number != open.next) {
                    let _ = write!(value, " value=\"{number}\"");
                }
            }
            _ => {
                let tag = match format {
                    None => "ul".to_owned(),
                    Some("1") => "ol".to_owned(),
                    Some(format) => format!("ol type=\"{format}\""),
                };
                let start = match item.number {
                    Some(number) if number != 1 => format!(" start=\"{number}\""),
                    _ => String::new(),
                };
                let _ = writeln!(self.body, "<{tag}{start}>");
                self.lists.push(OpenList {
                    format,
                    level: item.level,
                    next: 1,
                });
            }
        }
        if let Some(open) = self.lists.last_mut() {
            open.next = item.number.map_or(1, |number| number.saturating_add(1));
        }
        let inline = self.inline(paragraph);
        let content = match paragraph.style.heading {
            Some(level) => {
                let tag = heading_tag(level);
                format!("<{tag}>{inline}</{tag}>")
            }
            None => inline,
        };
        let _ = write!(self.body, "<li{attributes}{value}>{content}");
    }

    fn close_list(&mut self) {
        if let Some(open) = self.lists.pop() {
            let tag = if open.format.is_some() { "ol" } else { "ul" };
            let _ = writeln!(self.body, "</li>\n</{tag}>");
        }
    }

    fn close_lists(&mut self) {
        while !self.lists.is_empty() {
            self.close_list();
        }
    }

    fn write_table(&mut self, table: &SimpleTable) {
        if table.rows.is_empty() {
            return;
        }
        self.body.push_str(match table.direction {
            TextDirection::RightToLeft => "<table dir=\"rtl\">\n",
            TextDirection::LeftToRight => "<table>\n",
        });
        let (head, body) = table.rows.split_at(usize::from(table.header));
        self.write_rows("thead", "th", table.direction, head);
        self.write_rows("tbody", "td", table.direction, body);
        self.body.push_str("</table>\n");
    }

    fn write_rows(&mut self, group: &str, tag: &str, direction: TextDirection, rows: &[TableRow]) {
        if rows.is_empty() {
            return;
        }
        let _ = writeln!(self.body, "<{group}>");
        for row in rows {
            self.body.push_str("<tr>");
            for cell in &row.cells {
                if let [paragraph] = cell.paragraphs.as_slice() {
                    let inline = self.inline(paragraph);
                    let plain = inline.is_empty()
                        || (paragraph.style.direction == direction
                            && paragraph.style.alignment == ParagraphAlignment::Start);
                    let attributes = if plain {
                        String::new()
                    } else {
                        paragraph_attributes(paragraph)
                    };
                    let _ = write!(self.body, "<{tag}{attributes}>{inline}");
                } else {
                    let _ = write!(self.body, "<{tag}>");
                    for paragraph in &cell.paragraphs {
                        let inline = self.inline(paragraph);
                        if !inline.is_empty() {
                            let attributes = paragraph_attributes(paragraph);
                            let _ = write!(self.body, "<p{attributes}>{inline}</p>");
                        }
                    }
                }
                let _ = write!(self.body, "</{tag}>");
            }
            self.body.push_str("</tr>\n");
        }
        let _ = writeln!(self.body, "</{group}>");
    }

    fn write_image(&mut self, image: &Image) {
        let alt = image
            .alt_text
            .as_deref()
            .filter(|text| !text.trim().is_empty())
            .or(image.description.as_deref())
            .unwrap_or("");
        let alt = self.sanitize(alt);
        let media = self.document.media.get(&image.media);
        let types = self.image_types();
        let already_embedded = self
            .xhtml
            .as_ref()
            .is_some_and(|xhtml| xhtml.has_image(&image.media));
        let Some((media, media_type)) = media
            .map(|media| (media, media.media_type.to_ascii_lowercase()))
            .filter(|(_, media_type)| types.contains(&media_type.as_str()))
        else {
            self.omissions.images += 1;
            return self.write_image_note(&alt);
        };
        if media.bytes.is_empty() {
            self.omissions.empty_images += 1;
            return self.write_image_note(&alt);
        }
        if !signature_matches(&media_type, &media.bytes) {
            self.omissions.damaged_images += 1;
            return self.write_image_note(&alt);
        }
        if media.bytes.len() > MAX_HTML_IMAGE_BYTES
            || (!already_embedded
                && self.embedded_bytes + media.bytes.len() > MAX_HTML_IMAGES_TOTAL_BYTES)
        {
            self.omissions.images += 1;
            return self.write_image_note(&alt);
        }
        if !already_embedded {
            self.embedded_bytes += media.bytes.len();
        }
        if image.flip_horizontal || image.flip_vertical || image.rotation_degrees != 0 {
            self.omissions.image_transforms += 1;
        }
        let void = self.void();
        let source = match self.xhtml.as_mut() {
            Some(xhtml) => xhtml.image_path(&image.media, &media_type),
            None => format!("data:{media_type};base64,{}", base64(&media.bytes)),
        };
        let _ = writeln!(
            self.body,
            "<figure><img src=\"{source}\" alt=\"{}\"{void}</figure>",
            escape_attribute(&alt)
        );
    }

    fn write_image_note(&mut self, alt: &str) {
        let label = if alt.is_empty() {
            "[image omitted]".to_owned()
        } else {
            format!("[image omitted: {}]", escape_attribute(alt))
        };
        let _ = writeln!(self.body, "<p class=\"note\" dir=\"ltr\">{label}</p>");
    }

    fn inline(&mut self, paragraph: &Paragraph) -> String {
        let mut output = String::new();
        let mut open_link: Option<&Link> = None;
        for run in &paragraph.runs {
            let target = run.link.as_ref().filter(|link| self.link_is_safe(link));
            if run.link.is_some() && target.is_none() && !run.text.is_empty() {
                self.omissions.links += 1;
            }
            if open_link != target {
                if open_link.is_some() {
                    output.push_str("</a>");
                }
                if let Some(link) = target {
                    output.push_str("<a href=\"");
                    output.push_str(&escape_attribute(&link.target));
                    output.push('"');
                    if let Some(title) = &link.title {
                        let title = self.sanitize(title);
                        output.push_str(" title=\"");
                        output.push_str(&escape_attribute(&title));
                        output.push('"');
                    }
                    output.push_str(" rel=\"noopener noreferrer\">");
                }
                open_link = target;
            }
            self.write_run(run, paragraph.style.direction, &mut output);
        }
        if open_link.is_some() {
            output.push_str("</a>");
        }
        output
    }

    fn write_run(&mut self, run: &Run, paragraph_direction: TextDirection, output: &mut String) {
        if let Some(image) = &run.image {
            self.omissions.inline_images += 1;
            let label = image
                .alt_text
                .as_deref()
                .filter(|text| !text.trim().is_empty())
                .or(image.description.as_deref())
                .map(|text| format!("[image: {}]", self.sanitize(text)))
                .unwrap_or_else(|| "[image]".to_owned());
            output.push_str(&self.escaped(&label));
        }
        if run.text.is_empty() {
            return;
        }
        let style = &run.style;
        if style.font_family.is_some()
            || style.font_size_half_points.is_some()
            || style.color.is_some()
        {
            self.omissions.text_styles += 1;
        }
        let direction = style
            .direction
            .filter(|direction| *direction != paragraph_direction);
        let tags: [(&str, bool); 6] = [
            ("strong", style.bold),
            ("em", style.italic),
            ("u", style.underline),
            ("s", style.strikethrough),
            ("code", style.name.as_deref() == Some("code")),
            ("span", direction.is_some()),
        ];
        for (tag, on) in tags {
            if on {
                output.push('<');
                output.push_str(tag);
                if let (true, Some(direction)) = (tag == "span", direction) {
                    let _ = write!(output, " dir=\"{}\"", direction_value(direction));
                }
                output.push('>');
            }
        }
        let cleaned = self.sanitize(&run.text);
        output.push_str(&self.escaped(&cleaned));
        for (tag, on) in tags.iter().rev() {
            if *on {
                let _ = write!(output, "</{tag}>");
            }
        }
    }

    fn escaped(&self, value: &str) -> String {
        let escaped = text::escape_text(value);
        if self.xhtml.is_some() {
            escaped.replace("<br>", "<br/>")
        } else {
            escaped
        }
    }

    fn sanitize(&mut self, value: &str) -> String {
        let (cleaned, removed) = text::remove_controls(value);
        self.omissions.controls += removed;
        cleaned
    }

    fn link_is_safe(&self, link: &Link) -> bool {
        let target = link.target.as_str();
        target.len() <= MAX_LINK_BYTES
            && !target
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
            && ["http://", "https://", "mailto:"].iter().any(|scheme| {
                strip_link_scheme(target, scheme).is_some_and(|rest| !rest.is_empty())
            })
    }

    fn head(&self, fallback_title: &str) -> String {
        let metadata = &self.document.metadata;
        let mut head = String::from("<!DOCTYPE html>\n<html");
        if let Some(language) = metadata.language.as_deref().and_then(safe_language) {
            let _ = write!(head, " lang=\"{language}\"");
        }
        head.push_str(">\n<head>\n<meta charset=\"utf-8\">\n");
        head.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\n");
        head.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
        let title = self.title(fallback_title);
        let _ = writeln!(head, "<title>{}</title>", text::escape_text(&title));
        for author in &metadata.authors {
            let author = collapse_whitespace(author);
            if !author.is_empty() {
                let _ = writeln!(
                    head,
                    "<meta name=\"author\" content=\"{}\">",
                    escape_attribute(&author)
                );
            }
        }
        if let Some(description) = metadata.description.as_deref() {
            let description = collapse_whitespace(description);
            if !description.is_empty() {
                let _ = writeln!(
                    head,
                    "<meta name=\"description\" content=\"{}\">",
                    escape_attribute(&description)
                );
            }
        }
        let keywords: Vec<String> = metadata
            .keywords
            .iter()
            .map(|keyword| collapse_whitespace(keyword))
            .filter(|keyword| !keyword.is_empty())
            .collect();
        if !keywords.is_empty() {
            let _ = writeln!(
                head,
                "<meta name=\"keywords\" content=\"{}\">",
                escape_attribute(&keywords.join(", "))
            );
        }
        let _ = writeln!(head, "<style>{STYLESHEET}</style>\n</head>");
        head
    }

    fn title(&self, fallback_title: &str) -> String {
        let declared = self
            .document
            .metadata
            .title
            .as_deref()
            .map(collapse_whitespace)
            .filter(|title| !title.is_empty());
        let heading = || {
            self.document
                .sections
                .iter()
                .flat_map(|section| &section.blocks)
                .find_map(|block| match block {
                    DocumentBlock::Paragraph(paragraph) if paragraph.style.heading.is_some() => {
                        let text: String =
                            paragraph.runs.iter().map(|run| run.text.as_str()).collect();
                        Some(collapse_whitespace(&text)).filter(|title| !title.is_empty())
                    }
                    _ => None,
                })
        };
        let title = declared
            .or_else(heading)
            .or_else(|| Some(collapse_whitespace(fallback_title)).filter(|title| !title.is_empty()))
            .unwrap_or_else(|| "Document".to_owned());
        let (title, _) = text::remove_controls(&title);
        title.chars().take(MAX_TITLE_CHARS).collect()
    }

    fn diagnostics(&self) -> Vec<Diagnostic> {
        let document = self.document;
        let target = self.target();
        let epub = self.xhtml.is_some();
        let image_types = if epub {
            "PNG, JPEG, GIF and WebP"
        } else {
            "PNG, JPEG, GIF, WebP and BMP"
        };
        let pick = |html: HtmlWriteReason, epub_reason: EpubWriteReason| {
            if epub {
                epub_reason.reason()
            } else {
                html.reason()
            }
        };
        let mut diagnostics = document.diagnostics.clone();
        let mut warn = |construct: &str,
                        action: DiagnosticAction,
                        impact: FidelityImpact,
                        message: String,
                        reason: super::DiagnosticReason| {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::UnsupportedContent,
                severity: DiagnosticSeverity::Warning,
                location: DiagnosticLocation::default(),
                construct: construct.to_owned(),
                action,
                fidelity_impact: impact,
                message,
                reason: Some(reason),
            });
        };
        if !document.header_footers.is_empty() {
            warn(
                "headers and footers",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                format!("{target} output does not include header or footer content."),
                pick(
                    HtmlWriteReason::HeadersFootersOmitted,
                    EpubWriteReason::HeadersFootersOmitted,
                ),
            );
        }
        if document.metadata.subject.is_some() && self.xhtml.is_none() {
            warn(
                "metadata",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "The document subject has no HTML equivalent and was not written.".to_owned(),
                HtmlWriteReason::MetadataOmitted.reason(),
            );
        }
        if !document.pages.is_empty() {
            warn(
                "fixed pages",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                format!("Fixed-page geometry is outside the reflowable {target} output."),
                pick(
                    HtmlWriteReason::FixedPagesOmitted,
                    EpubWriteReason::FixedPagesOmitted,
                ),
            );
        }
        let counted = [
            (
                self.omissions.images,
                "image",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Omitted images: {count}. {target} output embeds only {image_types} images within the per-image and total size caps; a note marks each omission.",
                pick(HtmlWriteReason::ImageOmitted, EpubWriteReason::ImageOmitted),
            ),
            (
                self.omissions.empty_images,
                "empty image",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Images with no bytes: {count}. An empty image part cannot be shown; a note marks each omission.",
                pick(HtmlWriteReason::ImageEmpty, EpubWriteReason::ImageEmpty),
            ),
            (
                self.omissions.damaged_images,
                "damaged image",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Images whose bytes are not their declared type: {count}. {target} output leaves them out; a note marks each omission.",
                pick(HtmlWriteReason::ImageMismatched, EpubWriteReason::ImageMismatched),
            ),
            (
                self.omissions.inline_images,
                "inline image",
                DiagnosticAction::Substituted,
                FidelityImpact::PartialContent,
                "Inline images written as text: {count}. The document model carries no pixel data for inline images; their description is kept as text.",
                pick(HtmlWriteReason::InlineImageOmitted, EpubWriteReason::InlineImageOmitted),
            ),
            (
                self.omissions.image_transforms,
                "image transform",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "Images with a flip or rotation: {count}. {target} output shows them unflipped and unrotated.",
                pick(HtmlWriteReason::ImageTransformOmitted, EpubWriteReason::ImageTransformOmitted),
            ),
            (
                self.omissions.links,
                "hyperlink target",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "Links written as plain text: {count}. Only http, https and mailto links are retained; link text remains.",
                pick(HtmlWriteReason::LinkInert, EpubWriteReason::LinkInert),
            ),
            (
                self.omissions.controls,
                "control characters",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "Removed control characters: {count}. {target} cannot carry them.",
                pick(HtmlWriteReason::ControlRemoved, EpubWriteReason::ControlRemoved),
            ),
            (
                self.omissions.text_styles,
                "text style",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "Runs with a font, size or colour: {count}. {target} output uses its own readable defaults; bold, italic, underline and code are kept.",
                pick(HtmlWriteReason::TextStyleOmitted, EpubWriteReason::TextStyleOmitted),
            ),
            (
                self.omissions.list_markers,
                "list marker",
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "List items with another marker: {count}. {target} lists hold digits, letters and roman numbers; any other marker, such as 2.1, is written as the item's number.",
                pick(HtmlWriteReason::ListMarkerChanged, EpubWriteReason::ListMarkerChanged),
            ),
        ];
        for (count, construct, action, impact, template, reason) in counted {
            if count > 0 {
                warn(
                    construct,
                    action,
                    impact,
                    template
                        .replace("{count}", &count.to_string())
                        .replace("{target}", target)
                        .replace("{image_types}", image_types),
                    reason.with("count", count),
                );
            }
        }
        diagnostics
    }
}

fn held_format(number: u32, marker: &str) -> Option<&'static str> {
    let marker = marker.trim_matches(['(', ')', '.', ' ']);
    LIST_FORMATS
        .into_iter()
        .find(|format| format_number(number, format) == marker)
}

fn signature_matches(media_type: &str, bytes: &[u8]) -> bool {
    match media_type {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]),
        "image/bmp" => bytes.starts_with(b"BM"),
        _ => true,
    }
}

fn paragraph_attributes(paragraph: &Paragraph) -> String {
    let class = match paragraph.style.alignment {
        ParagraphAlignment::Start => "",
        ParagraphAlignment::Center => " class=\"center\"",
        ParagraphAlignment::End => " class=\"end\"",
        ParagraphAlignment::Justify => " class=\"justify\"",
    };
    format!(
        " dir=\"{}\"{class}",
        direction_value(paragraph.style.direction)
    )
}

fn direction_value(direction: TextDirection) -> &'static str {
    match direction {
        TextDirection::LeftToRight => "ltr",
        TextDirection::RightToLeft => "rtl",
    }
}

fn heading_depth(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::Level1 => 1,
        HeadingLevel::Level2 => 2,
        HeadingLevel::Level3 => 3,
        HeadingLevel::Level4 => 4,
        HeadingLevel::Level5 => 5,
        HeadingLevel::Level6 => 6,
    }
}

fn heading_tag(level: HeadingLevel) -> &'static str {
    match level {
        HeadingLevel::Level1 => "h1",
        HeadingLevel::Level2 => "h2",
        HeadingLevel::Level3 => "h3",
        HeadingLevel::Level4 => "h4",
        HeadingLevel::Level5 => "h5",
        HeadingLevel::Level6 => "h6",
    }
}

mod text;
mod xhtml;
