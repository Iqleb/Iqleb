use std::collections::BTreeMap;

use super::super::bidi::first_strong_direction;
use super::super::docx_write::{jpeg_dimensions, png_dimensions};
use super::super::epub::content::display_size;
use super::super::odt::format_number;
use super::super::{
    drop_xml_invalid, Document, DocumentBlock, Image, MediaId, Paragraph, SimpleTable,
    TextDirection,
};
use super::styles::{heading_number, Catalog, ListKey, ParagraphKey, TextKey};
use super::text::{escape, Spacing};
use super::{
    OdtWriteError, MARGIN_CM, MAX_ODT_CONTENT_BYTES, MAX_ODT_IMAGES_TOTAL_BYTES,
    MAX_ODT_IMAGE_BYTES, PAGE_HEIGHT_CM, PAGE_WIDTH_CM,
};
use crate::document_security::is_inert_hyperlink_target;

const MAX_NODES: u64 = 450_000;
const MAX_LINK_BYTES: usize = 2_048;
const MAX_IMAGES: usize = 4_096;
const EMU_PER_CENTIMETRE: f64 = 360_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Loss {
    Link,
    Anchor,
    Image,
    ListMarker,
    SectionHeaders,
}

type PlacedImage = (String, (u64, u64));

pub(super) struct Placed {
    pub(super) path: String,
    pub(super) media_type: &'static str,
    dimensions: (u64, u64),
}

const MAX_MARKER_AFFIX_CHARS: usize = 8;
const MARKER_FORMATS: [&str; 5] = ["1", "a", "A", "i", "I"];

fn list_key(number: u32, marker: &str) -> Option<ListKey> {
    MARKER_FORMATS.into_iter().find_map(|format| {
        let (prefix, suffix) = marker.split_once(&format_number(number, format))?;
        let short = |affix: &str| affix.chars().count() <= MAX_MARKER_AFFIX_CHARS;
        (short(prefix) && short(suffix)).then(|| ListKey {
            prefix: prefix.to_owned(),
            format,
            suffix: suffix.to_owned(),
        })
    })
}

struct OpenList {
    numbered: bool,
    style: String,
    next: u32,
    item_open: bool,
}

#[derive(Default)]
struct Lists {
    open: Vec<OpenList>,
}

impl Lists {
    fn close_to(&mut self, depth: usize, out: &mut String) {
        while self.open.len() > depth {
            if let Some(list) = self.open.pop() {
                if list.item_open {
                    out.push_str("</text:list-item>");
                }
                out.push_str("</text:list>");
            }
        }
    }

    fn open_list(&mut self, numbered: bool, style: &str, out: &mut String) {
        out.push_str(&format!("<text:list text:style-name=\"{style}\">"));
        self.open.push(OpenList {
            numbered,
            style: style.to_owned(),
            next: 1,
            item_open: false,
        });
    }

    fn style_at(&self, level: usize) -> Option<(bool, String)> {
        self.open
            .get(level)
            .map(|list| (list.numbered, list.style.clone()))
    }

    fn enter(
        &mut self,
        level: usize,
        (numbered, style): (bool, String),
        number: Option<u32>,
        out: &mut String,
    ) {
        self.close_to(level + 1, out);
        while self.open.len() < level {
            let (kind, parent) = self
                .open
                .last()
                .map_or((false, "IqlebBullets".to_owned()), |list| {
                    (list.numbered, list.style.clone())
                });
            self.open_list(kind, &parent, out);
            if let Some(list) = self.open.last_mut() {
                out.push_str("<text:list-item>");
                list.item_open = true;
            }
        }
        if self
            .open
            .get(level)
            .is_some_and(|list| list.numbered != numbered || list.style != style)
        {
            self.close_to(level, out);
        }
        if self.open.len() == level {
            self.open_list(numbered, &style, out);
        }
        let list = &mut self.open[level];
        if list.item_open {
            out.push_str("</text:list-item>");
        }
        let explicit = number.filter(|number| *number != list.next);
        match explicit {
            Some(number) if numbered => {
                out.push_str(&format!("<text:list-item text:start-value=\"{number}\">"));
                list.next = number.saturating_add(1);
            }
            _ => {
                out.push_str("<text:list-item>");
                list.next = list.next.saturating_add(1);
            }
        }
        list.item_open = true;
    }
}

pub(super) struct BodyWriter<'a> {
    document: &'a Document,
    cancelled: &'a dyn Fn() -> bool,
    pub(super) catalog: Catalog,
    pub(super) images: BTreeMap<MediaId, Option<Placed>>,
    pub(super) image_order: Vec<MediaId>,
    pub(super) losses: BTreeMap<Loss, u64>,
    pub(super) dropped: BTreeMap<char, usize>,
    image_bytes: usize,
    tables: u64,
    nodes: u64,
    pending_break: bool,
    pending_master: Option<usize>,
}

impl<'a> BodyWriter<'a> {
    pub(super) fn new(document: &'a Document, cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            document,
            cancelled,
            catalog: Catalog::default(),
            images: BTreeMap::new(),
            image_order: Vec::new(),
            losses: BTreeMap::new(),
            dropped: BTreeMap::new(),
            image_bytes: 0,
            tables: 0,
            nodes: 0,
            pending_break: false,
            pending_master: None,
        }
    }

    pub(super) fn start_master(&mut self, index: usize) {
        self.pending_master = Some(index);
    }

    fn lose(&mut self, loss: Loss) {
        *self.losses.entry(loss).or_default() += 1;
    }

    fn node(&mut self, count: u64) -> Result<(), OdtWriteError> {
        self.nodes = self.nodes.saturating_add(count);
        if self.nodes > MAX_NODES {
            return Err(OdtWriteError::LimitExceeded {
                limit: MAX_NODES as usize,
                unit: "node",
            });
        }
        Ok(())
    }

    fn checkpoint(&self, out: &str) -> Result<(), OdtWriteError> {
        if (self.cancelled)() {
            return Err(OdtWriteError::Cancelled);
        }
        if out.len() > MAX_ODT_CONTENT_BYTES {
            return Err(OdtWriteError::LimitExceeded {
                limit: MAX_ODT_CONTENT_BYTES,
                unit: "byte",
            });
        }
        Ok(())
    }

    pub(super) fn blocks(
        &mut self,
        blocks: &[DocumentBlock],
        out: &mut String,
    ) -> Result<(), OdtWriteError> {
        let mut lists = Lists::default();
        for block in blocks {
            self.checkpoint(out)?;
            match block {
                DocumentBlock::Paragraph(paragraph) => {
                    self.listed_paragraph(paragraph, &mut lists, out)?;
                }
                DocumentBlock::Table(table) => {
                    self.flush_break(out)?;
                    match table.list_level {
                        Some(level) => {
                            let level = usize::from(level);
                            let current = lists
                                .style_at(level)
                                .unwrap_or_else(|| (false, "IqlebBullets".to_owned()));
                            lists.enter(level, current, None, out);
                        }
                        None => lists.close_to(0, out),
                    }
                    self.table(table, out)?;
                }
                DocumentBlock::Image(image) => {
                    self.flush_break(out)?;
                    lists.close_to(0, out);
                    self.image(image, out)?;
                }
                DocumentBlock::PageBreak => {
                    self.flush_break(out)?;
                    self.pending_break = true;
                }
            }
        }
        lists.close_to(0, out);
        self.flush_break(out)
    }

    pub(super) fn paragraphs(
        &mut self,
        paragraphs: &[Paragraph],
        out: &mut String,
    ) -> Result<(), OdtWriteError> {
        let mut lists = Lists::default();
        for paragraph in paragraphs {
            self.listed_paragraph(paragraph, &mut lists, out)?;
        }
        lists.close_to(0, out);
        Ok(())
    }

    fn flush_break(&mut self, out: &mut String) -> Result<(), OdtWriteError> {
        if self.pending_break || self.pending_master.is_some() {
            let break_before = std::mem::take(&mut self.pending_break);
            self.paragraph(&Paragraph::default(), break_before, out)?;
        }
        Ok(())
    }

    fn listed_paragraph(
        &mut self,
        paragraph: &Paragraph,
        lists: &mut Lists,
        out: &mut String,
    ) -> Result<(), OdtWriteError> {
        match &paragraph.list {
            Some(item) => {
                let style = match item.number {
                    Some(number) => (true, self.numbered_style(number, &item.marker)),
                    None => (false, "IqlebBullets".to_owned()),
                };
                lists.enter(usize::from(item.level), style, item.number, out);
            }
            None => lists.close_to(0, out),
        }
        let break_before = std::mem::take(&mut self.pending_break);
        self.paragraph(paragraph, break_before, out)
    }

    fn numbered_style(&mut self, number: u32, marker: &str) -> String {
        if marker == format!("{number}.") {
            return "IqlebNumbers".to_owned();
        }
        let style = list_key(number, marker).and_then(|key| self.catalog.list(key));
        style.unwrap_or_else(|| {
            self.lose(Loss::ListMarker);
            "IqlebNumbers".to_owned()
        })
    }

    fn paragraph(
        &mut self,
        paragraph: &Paragraph,
        break_before: bool,
        out: &mut String,
    ) -> Result<(), OdtWriteError> {
        self.node(1 + paragraph.runs.len() as u64)?;
        let joined: String = paragraph.runs.iter().map(|run| run.text.as_str()).collect();
        let rtl_content = first_strong_direction(&joined) == TextDirection::RightToLeft;
        let master = self.pending_master.take();
        let key = ParagraphKey::of(&paragraph.style, rtl_content, break_before, master);
        if paragraph.style.heading.is_none() {
            if let Some(name) = &paragraph.style.name {
                self.catalog.name(name);
            }
        }
        let style = if key.is_inherited() {
            key.parent().to_owned()
        } else {
            self.catalog.paragraph(key)
        };
        let (open, close) = match paragraph.style.heading {
            Some(level) => (
                format!(
                    "<text:h text:style-name=\"{style}\" text:outline-level=\"{}\">",
                    heading_number(level)
                ),
                "</text:h>",
            ),
            None => (format!("<text:p text:style-name=\"{style}\">"), "</text:p>"),
        };
        out.push_str(&open);
        let mut spacing = Spacing::new();
        let last = paragraph.runs.len().saturating_sub(1);
        for (index, run) in paragraph.runs.iter().enumerate() {
            let (text, dropped) = drop_xml_invalid(&run.text);
            for character in dropped {
                *self.dropped.entry(character.character).or_default() += character.count;
            }
            let link = match &run.link {
                Some(link) if self.writable_link(&link.target) => {
                    let continued = index > 0 && paragraph.runs[index - 1].link == run.link;
                    if link.target.starts_with('#') && !continued {
                        self.lose(Loss::Anchor);
                    }
                    Some(link)
                }
                Some(_) => {
                    self.lose(Loss::Link);
                    None
                }
                None => None,
            };
            if let Some(link) = link {
                out.push_str(&format!(
                    "<text:a xlink:type=\"simple\" xlink:href=\"{}\"{}>",
                    escape(&link.target),
                    link.title
                        .as_deref()
                        .map(|title| format!(" office:title=\"{}\"", escape(title)))
                        .unwrap_or_default()
                ));
            }
            let key = TextKey::of(&run.style);
            let span = (!key.is_plain()).then(|| self.catalog.text(key));
            if let Some(span) = &span {
                out.push_str(&format!("<text:span text:style-name=\"{span}\">"));
            }
            spacing.encode(&text, index == last, out);
            spacing.end_run(out);
            if span.is_some() {
                out.push_str("</text:span>");
            }
            if link.is_some() {
                out.push_str("</text:a>");
            }
        }
        out.push_str(close);
        Ok(())
    }

    fn writable_link(&self, target: &str) -> bool {
        target.len() <= MAX_LINK_BYTES
            && (is_inert_hyperlink_target(target)
                || super::super::model::is_same_document_fragment(target))
    }

    fn table(&mut self, table: &SimpleTable, out: &mut String) -> Result<(), OdtWriteError> {
        let width = table
            .rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0);
        if width == 0 {
            return Ok(());
        }
        self.tables += 1;
        self.node((table.rows.len() as u64).saturating_mul(width as u64 * 2))?;
        out.push_str(&format!(
            "<table:table table:name=\"Table{}\" table:style-name=\"IqlebTable\"><table:table-column table:number-columns-repeated=\"{width}\"/>",
            self.tables
        ));
        for row in &table.rows {
            out.push_str("<table:table-row>");
            for cell in &row.cells {
                self.checkpoint(out)?;
                out.push_str(
                    "<table:table-cell table:style-name=\"IqlebCell\" office:value-type=\"string\">",
                );
                if cell.paragraphs.is_empty() {
                    out.push_str("<text:p text:style-name=\"Standard\"/>");
                } else {
                    self.paragraphs(&cell.paragraphs, out)?;
                }
                out.push_str("</table:table-cell>");
            }
            for _ in row.cells.len()..width {
                out.push_str(
                    "<table:table-cell table:style-name=\"IqlebCell\" office:value-type=\"string\"><text:p text:style-name=\"Standard\"/></table:table-cell>",
                );
            }
            out.push_str("</table:table-row>");
        }
        out.push_str("</table:table>");
        Ok(())
    }

    fn place(&mut self, id: &MediaId) -> Result<Option<PlacedImage>, OdtWriteError> {
        if let Some(known) = self.images.get(id) {
            return Ok(known
                .as_ref()
                .map(|placed| (placed.path.clone(), placed.dimensions)));
        }
        let Some(media) = self.document.media.get(id) else {
            return Ok(None);
        };
        let detected = match media.media_type.as_str() {
            "image/png" => png_dimensions(&media.bytes)
                .map(|(width, height)| ("png", "image/png", u64::from(width), u64::from(height))),
            "image/jpeg" => jpeg_dimensions(&media.bytes)
                .map(|(width, height)| ("jpg", "image/jpeg", u64::from(width), u64::from(height))),
            _ => None,
        };
        let placed = match detected {
            Some((extension, media_type, width, height))
                if media.bytes.len() <= MAX_ODT_IMAGE_BYTES
                    && self.image_order.len() < MAX_IMAGES =>
            {
                self.image_bytes = self.image_bytes.saturating_add(media.bytes.len());
                if self.image_bytes > MAX_ODT_IMAGES_TOTAL_BYTES {
                    return Err(OdtWriteError::LimitExceeded {
                        limit: MAX_ODT_IMAGES_TOTAL_BYTES,
                        unit: "byte",
                    });
                }
                self.image_order.push(id.clone());
                Some(Placed {
                    path: format!("Pictures/image{}.{extension}", self.image_order.len()),
                    media_type,
                    dimensions: (width, height),
                })
            }
            _ => None,
        };
        let result = placed
            .as_ref()
            .map(|placed| (placed.path.clone(), placed.dimensions));
        self.images.insert(id.clone(), placed);
        Ok(result)
    }

    fn image(&mut self, image: &Image, out: &mut String) -> Result<(), OdtWriteError> {
        let Some((path, (pixel_width, pixel_height))) = self.place(&image.media)? else {
            self.lose(Loss::Image);
            return Ok(());
        };
        self.node(2)?;
        let (width_emu, height_emu) = match image.size {
            Some(size) if size.width_emu > 0 && size.height_emu > 0 => {
                (size.width_emu, size.height_emu)
            }
            _ => {
                let size = display_size(pixel_width, pixel_height);
                (size.width_emu, size.height_emu)
            }
        };
        let (width, height) = (
            width_emu as f64 / EMU_PER_CENTIMETRE,
            height_emu as f64 / EMU_PER_CENTIMETRE,
        );
        let scale = ((PAGE_WIDTH_CM - 2.0 * MARGIN_CM) / width)
            .min((PAGE_HEIGHT_CM - 2.0 * MARGIN_CM) / height)
            .min(1.0);
        let name = self
            .image_order
            .iter()
            .position(|id| *id == image.media)
            .map_or(0, |index| index + 1);
        out.push_str(&format!(
            "<text:p text:style-name=\"Standard\"><draw:frame draw:style-name=\"IqlebFrame\" draw:name=\"Image{name}\" text:anchor-type=\"as-char\" svg:width=\"{:.6}cm\" svg:height=\"{:.6}cm\" draw:z-index=\"0\"><draw:image xlink:href=\"{path}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>",
            (width * scale).max(1.0 / EMU_PER_CENTIMETRE),
            (height * scale).max(1.0 / EMU_PER_CENTIMETRE)
        ));
        if let Some(alt) = &image.alt_text {
            out.push_str(&format!(
                "<svg:title>{}</svg:title>",
                escape(&drop_xml_invalid(alt).0)
            ));
        }
        if let Some(description) = &image.description {
            out.push_str(&format!(
                "<svg:desc>{}</svg:desc>",
                escape(&drop_xml_invalid(description).0)
            ));
        }
        out.push_str("</draw:frame></text:p>");
        Ok(())
    }

    pub(super) fn note_section_headers(&mut self) {
        self.lose(Loss::SectionHeaders);
    }
}
