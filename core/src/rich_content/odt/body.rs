use std::collections::BTreeMap;

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, Event};
use quick_xml::reader::NsReader;

use crate::document_security::{is_inert_hyperlink_target, SafetyCode, SafetyError, WorkControl};

use super::super::bidi::{first_strong_direction, is_strong_ltr, is_strong_rtl};
use super::super::model::is_same_document_fragment;
use super::super::table_copies::TableCopies;
use super::super::{
    DocumentBlock, EmbeddedMedia, HeadingLevel, Link, ListItem, MediaId, Paragraph,
    ParagraphAlignment, ParagraphStyle, Run, TextDirection, TextStyle,
};
use super::images::{Capture, CaptureKind, FrameImage, Retained};
use super::lists::{format_number, LAST_LIST_LEVEL};
use super::omission::{Counts, Omission};
use super::package::Package;
use super::styles::{ListLevel, Styles, TextProps};
use super::tables::TableState;
use super::xml::{attributes, key, xml_error, Attributes};

const MAX_MODEL_NODES: u64 = 500_000;
const MAX_SPACES: usize = 1_000;
const GENERIC_STYLES: [&str; 5] = [
    "Standard",
    "Default Paragraph Style",
    "Text body",
    "Body Text",
    "Text Body",
];
const SKIPPED: [&str; 11] = [
    "office:automatic-styles",
    "office:font-face-decls",
    "office:scripts",
    "office:settings",
    "text:sequence-decls",
    "text:variable-decls",
    "text:user-field-decls",
    "text:dde-connection-decls",
    "text:note-citation",
    "draw:contour-polygon",
    "draw:contour-path",
];
const DRAWINGS: [&str; 18] = [
    "draw:object",
    "draw:object-ole",
    "draw:plugin",
    "draw:applet",
    "draw:floating-frame",
    "draw:g",
    "draw:custom-shape",
    "draw:rect",
    "draw:ellipse",
    "draw:circle",
    "draw:line",
    "draw:polyline",
    "draw:polygon",
    "draw:path",
    "draw:connector",
    "draw:caption",
    "draw:measure",
    "draw:page-thumbnail",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Body,
    Masters,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum MasterPart {
    Header,
    HeaderFirst,
    HeaderLeft,
    Footer,
    FooterFirst,
    FooterLeft,
}

pub(super) enum SinkKind {
    Main,
    Note,
    Master(MasterPart),
}

pub(super) struct Sink {
    pub(super) kind: SinkKind,
    pub(super) blocks: Vec<DocumentBlock>,
    pub(super) tables_base: usize,
    pub(super) pending_item: Option<ListItem>,
}

enum Frame {
    Plain,
    Para,
    Span,
    Link,
    List,
    Item,
    Table,
    Row,
    Cell,
    Sink,
    Image,
    Capture,
}

enum Opened {
    Frame(Frame),
    Skip,
}

pub(super) struct Para {
    heading: Option<HeadingLevel>,
    name: Option<String>,
    alignment: ParagraphAlignment,
    direction: Option<TextDirection>,
    page_break: bool,
    list: Option<ListItem>,
    number: Option<String>,
    props: TextProps,
    runs: Vec<Run>,
    collapsible: bool,
    continuation: bool,
    master: Option<String>,
}

pub(super) struct MasterPage {
    pub(super) name: String,
    pub(super) parts: BTreeMap<MasterPart, Vec<Paragraph>>,
}

#[derive(Default)]
pub(super) struct Body {
    pub(super) blocks: Vec<DocumentBlock>,
    pub(super) notes: Vec<DocumentBlock>,
    pub(super) media: BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) masters: Vec<MasterPage>,
    pub(super) breaks: Vec<(usize, String)>,
}

pub(super) struct Converter<'a> {
    pub(super) control: &'a WorkControl,
    pub(super) styles: &'a Styles,
    pub(super) package: &'a mut Package,
    pub(super) counts: &'a mut Counts,
    pub(super) mode: Mode,
    pub(super) media: BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) retained_bytes: u64,
    pub(super) pictures: BTreeMap<String, Retained>,
    pub(super) sinks: Vec<Sink>,
    pub(super) tables: Vec<TableState>,
    pub(super) frames: Vec<FrameImage>,
    pub(super) nodes: u64,
    pub(super) copies: TableCopies,
    stack: Vec<Frame>,
    skip: usize,
    paras: Vec<Para>,
    spans: Vec<TextProps>,
    links: Vec<Option<Link>>,
    lists: Vec<Option<String>>,
    counters: Vec<Option<u32>>,
    chapters: Vec<u32>,
    item_start: Option<u32>,
    counters_before: Vec<Option<u32>>,
    pending_item: Option<ListItem>,
    pub(super) capture: Option<Capture>,
    notes: Vec<DocumentBlock>,
    masters: Vec<MasterPage>,
    breaks: Vec<(usize, String)>,
    current_master: Option<String>,
}

impl<'a> Converter<'a> {
    pub(super) fn run(
        xml: &[u8],
        mode: Mode,
        styles: &'a Styles,
        package: &'a mut Package,
        counts: &'a mut Counts,
        control: &'a WorkControl,
    ) -> Result<Body, SafetyError> {
        let mut converter = Converter {
            control,
            styles,
            package,
            counts,
            mode,
            media: BTreeMap::new(),
            retained_bytes: 0,
            pictures: BTreeMap::new(),
            sinks: vec![Sink {
                kind: SinkKind::Main,
                blocks: Vec::new(),
                tables_base: 0,
                pending_item: None,
            }],
            tables: Vec::new(),
            frames: Vec::new(),
            nodes: 0,
            copies: TableCopies::default(),
            stack: Vec::new(),
            skip: 0,
            paras: Vec::new(),
            spans: Vec::new(),
            links: Vec::new(),
            lists: Vec::new(),
            counters: Vec::new(),
            chapters: Vec::new(),
            item_start: None,
            counters_before: Vec::new(),
            pending_item: None,
            capture: None,
            notes: Vec::new(),
            masters: Vec::new(),
            breaks: Vec::new(),
            current_master: styles.first_master().cloned(),
        };
        converter.read(xml)?;
        let blocks = converter
            .sinks
            .pop()
            .map(|sink| sink.blocks)
            .unwrap_or_default();
        Ok(Body {
            blocks,
            notes: converter.notes,
            media: converter.media,
            masters: converter.masters,
            breaks: converter.breaks,
        })
    }

    fn read(&mut self, xml: &[u8]) -> Result<(), SafetyError> {
        let mut reader = NsReader::from_reader(xml);
        let mut buffer = Vec::new();
        loop {
            self.control.checkpoint()?;
            let (namespace, event) = reader
                .read_resolved_event_into(&mut buffer)
                .map_err(xml_error)?;
            match event {
                Event::Start(element) => {
                    if self.skip > 0 {
                        self.skip += 1;
                    } else {
                        let name = key(&namespace, element.local_name());
                        let values = attributes(&reader, &element)?;
                        match self.open(&name, &values)? {
                            Opened::Frame(frame) => self.stack.push(frame),
                            Opened::Skip => self.skip = 1,
                        }
                    }
                }
                Event::Empty(element) => {
                    if self.skip == 0 {
                        let name = key(&namespace, element.local_name());
                        let values = attributes(&reader, &element)?;
                        if let Opened::Frame(frame) = self.open(&name, &values)? {
                            self.close(frame)?;
                        }
                    }
                }
                Event::End(_) => {
                    if self.skip > 0 {
                        self.skip -= 1;
                    } else {
                        let Some(frame) = self.stack.pop() else {
                            return Err(xml_error("an element closes that was never opened"));
                        };
                        self.close(frame)?;
                    }
                }
                Event::Text(content) => {
                    if self.skip == 0 {
                        self.text(&content)?;
                    }
                }
                Event::CData(content) => {
                    if self.skip == 0 {
                        self.text(&content)?;
                    }
                }
                Event::GeneralRef(reference) => {
                    if self.skip == 0 {
                        if let Some(value) = reference_text(&reference) {
                            self.text(&value)?;
                        }
                    }
                }
                Event::Eof => return Ok(()),
                _ => {}
            }
            buffer.clear();
        }
    }

    fn open(&mut self, name: &str, values: &Attributes) -> Result<Opened, SafetyError> {
        if name == "script:event-listener" {
            return Err(SafetyError::target(
                SafetyCode::ActiveContent,
                "odt-content",
                name,
                "event listeners and scripts are refused and never run",
            ));
        }
        if self.mode == Mode::Masters && self.sinks.len() == 1 {
            return Ok(self.open_master(name, values));
        }
        if SKIPPED.contains(&name) || (name.starts_with("text:") && name.ends_with("-source")) {
            return Ok(Opened::Skip);
        }
        if DRAWINGS.contains(&name) {
            self.counts.record(Omission::Drawing);
            return Ok(Opened::Skip);
        }
        let frame = match name {
            "office:annotation" | "office:annotation-end" => {
                if name == "office:annotation" {
                    self.counts.record(Omission::Comments);
                }
                return Ok(Opened::Skip);
            }
            "text:tracked-changes" => {
                self.counts.record(Omission::TrackedChanges);
                return Ok(Opened::Skip);
            }
            "office:forms" => {
                self.counts.record(Omission::FormControl);
                return Ok(Opened::Skip);
            }
            "text:p" | "text:h" => {
                self.start_paragraph(name, values)?;
                Frame::Para
            }
            "text:number" if self.paras.last().is_some_and(|para| para.number.is_some()) => {
                return Ok(Opened::Skip);
            }
            "text:span" => {
                self.start_span(values)?;
                Frame::Span
            }
            "text:a" => {
                let link = self.link(values);
                self.links.push(link);
                Frame::Link
            }
            "text:s" => {
                let count = values
                    .get("text:c")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, MAX_SPACES);
                self.append(&" ".repeat(count.min(MAX_SPACES)), false)?;
                Frame::Plain
            }
            "text:tab" => {
                self.append("\t", false)?;
                Frame::Plain
            }
            "text:line-break" => {
                self.append("\n", false)?;
                Frame::Plain
            }
            "text:list" => {
                self.start_list(values);
                Frame::List
            }
            "text:list-item" => {
                self.start_item(values);
                Frame::Item
            }
            "text:list-header" => {
                self.pending_item = None;
                Frame::Item
            }
            "text:note" => {
                self.counts.record(Omission::Notes);
                self.push_sink(SinkKind::Note);
                Frame::Sink
            }
            "table:table" => {
                if self.at_top_level() {
                    let master = values
                        .get("table:style-name")
                        .and_then(|style| self.styles.resolve("table", style).master);
                    if let Some(name) = master {
                        self.package.hold(name.len())?;
                        self.begin_master(name);
                    }
                }
                self.start_table();
                Frame::Table
            }
            "table:table-row" => {
                self.start_row(values);
                Frame::Row
            }
            "table:table-cell" | "table:covered-table-cell" => {
                self.start_cell(values);
                Frame::Cell
            }
            "draw:frame" => {
                self.frames.push(FrameImage::new(values));
                Frame::Image
            }
            "draw:image" => {
                if let Some(frame) = self.frames.last_mut() {
                    frame.set_href(values);
                }
                Frame::Plain
            }
            "draw:text-box" => {
                self.counts.record(Omission::TextBox);
                self.split_paragraph()?;
                Frame::Plain
            }
            "office:binary-data" => {
                self.capture = Some(Capture::new(CaptureKind::Binary));
                Frame::Capture
            }
            "svg:title" | "svg:desc" => {
                self.capture = Some(Capture::new(if name == "svg:title" {
                    CaptureKind::Title
                } else {
                    CaptureKind::Description
                }));
                Frame::Capture
            }
            _ => Frame::Plain,
        };
        Ok(Opened::Frame(frame))
    }

    fn open_master(&mut self, name: &str, values: &Attributes) -> Opened {
        let part = match name {
            "style:header" => Some(MasterPart::Header),
            "style:header-first" => Some(MasterPart::HeaderFirst),
            "style:header-left" => Some(MasterPart::HeaderLeft),
            "style:footer" => Some(MasterPart::Footer),
            "style:footer-first" => Some(MasterPart::FooterFirst),
            "style:footer-left" => Some(MasterPart::FooterLeft),
            _ => None,
        };
        if let Some(part) = part {
            self.push_sink(SinkKind::Master(part));
            return Opened::Frame(Frame::Sink);
        }
        match name {
            "office:document-styles" | "office:master-styles" => Opened::Frame(Frame::Plain),
            "style:master-page" => {
                let page = values
                    .get("style:name")
                    .filter(|page| self.styles.has_master(page));
                match page {
                    Some(page) if !self.masters.iter().any(|known| known.name == *page) => {
                        self.masters.push(MasterPage {
                            name: page.clone(),
                            parts: BTreeMap::new(),
                        });
                        Opened::Frame(Frame::Plain)
                    }
                    _ => Opened::Skip,
                }
            }
            _ => Opened::Skip,
        }
    }

    fn begin_master(&mut self, name: String) -> bool {
        if !self.styles.has_master(&name) {
            return false;
        }
        let blocks = self.sinks[0].blocks.len();
        if self.current_master.as_deref() == Some(name.as_str()) {
            if blocks > 0 {
                self.sinks[0].blocks.push(DocumentBlock::PageBreak);
            }
        } else {
            self.breaks.push((blocks, name.clone()));
            self.current_master = Some(name);
        }
        true
    }

    fn at_top_level(&self) -> bool {
        self.mode == Mode::Body && self.sinks.len() == 1 && self.tables.is_empty()
    }

    fn close(&mut self, frame: Frame) -> Result<(), SafetyError> {
        match frame {
            Frame::Plain => {}
            Frame::Para => self.end_paragraph()?,
            Frame::Span => {
                self.spans.pop();
            }
            Frame::Link => {
                self.links.pop();
            }
            Frame::List => {
                self.lists.pop();
                self.pending_item = None;
            }
            Frame::Item => self.pending_item = None,
            Frame::Table => self.end_table()?,
            Frame::Row => self.end_row()?,
            Frame::Cell => self.end_cell()?,
            Frame::Sink => self.pop_sink(),
            Frame::Image => self.end_frame()?,
            Frame::Capture => self.end_capture(),
        }
        Ok(())
    }

    pub(super) fn push_sink(&mut self, kind: SinkKind) {
        self.sinks.push(Sink {
            kind,
            blocks: Vec::new(),
            tables_base: self.tables.len(),
            pending_item: self.pending_item.take(),
        });
    }

    fn pop_sink(&mut self) {
        let Some(sink) = self.sinks.pop() else {
            return;
        };
        self.pending_item = sink.pending_item;
        match sink.kind {
            SinkKind::Main => {}
            SinkKind::Note => self.notes.extend(sink.blocks),
            SinkKind::Master(part) => {
                let has_text =
                    |paragraph: &Paragraph| paragraph.runs.iter().any(|run| !run.text.is_empty());
                let mut paragraphs = Vec::new();
                for block in sink.blocks {
                    match block {
                        DocumentBlock::Paragraph(paragraph) => paragraphs.push(paragraph),
                        DocumentBlock::Table(table) => {
                            let kept = paragraphs.len();
                            let cells = table.rows.into_iter().flat_map(|row| row.cells);
                            paragraphs
                                .extend(cells.flat_map(|cell| cell.paragraphs).filter(has_text));
                            if paragraphs.len() > kept {
                                self.counts.record(Omission::HeaderTable);
                            }
                        }
                        _ => {}
                    }
                }
                if paragraphs.iter().any(has_text) {
                    if let Some(page) = self.masters.last_mut() {
                        page.parts.insert(part, paragraphs);
                    }
                }
            }
        }
    }

    pub(super) fn add_nodes(&mut self, count: u64) -> Result<(), SafetyError> {
        self.nodes = self.nodes.saturating_add(count);
        within_model_limit(self.nodes)
    }

    fn start_paragraph(&mut self, name: &str, values: &Attributes) -> Result<(), SafetyError> {
        let resolved = values
            .get("text:style-name")
            .map(|style| self.styles.resolve("paragraph", style));
        let style_level = resolved.as_ref().and_then(|resolved| resolved.outline);
        let declared = (name == "text:h")
            .then(|| {
                values
                    .get("text:outline-level")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(1)
            })
            .or(style_level.filter(|level| *level > 0));
        let heading = declared.map(|level| {
            if level > 6 {
                self.counts.record(Omission::HeadingDepth);
            }
            heading_level(level)
        });
        let item = self.pending_item.take();
        let own = resolved
            .as_ref()
            .and_then(|resolved| resolved.list_style.clone());
        let chapter = if name == "text:h" {
            declared
        } else {
            resolved.as_ref().and_then(|resolved| resolved.chapter)
        };
        let list_header = values.get("text:is-list-header").map(String::as_str) == Some("true");
        let styles = self.styles;
        let list = self.lists.last();
        let levels = list
            .map(|list| list.as_ref().or(own.as_ref()))
            .and_then(|style| styles.lists.get(style?));
        let number = match (levels, &item) {
            _ if declared.is_none() || list_header || own.as_deref() == Some("") => None,
            (_, None) if list.is_some() => None,
            (Some(levels), Some(_)) => {
                let counts = self
                    .counters
                    .iter()
                    .map(|count| count.unwrap_or(1))
                    .collect();
                self.number_text(levels, counts)
            }
            _ => {
                let start = self.item_start.filter(|_| list.is_some());
                chapter.and_then(|level| self.chapter_number(level.max(1), values, start))
            }
        };
        let (props, alignment, direction, page_break, label, master) = match resolved {
            Some(resolved) => (
                if heading.is_some() {
                    TextProps::default()
                } else {
                    resolved.text
                },
                resolved.paragraph.alignment.unwrap_or_default(),
                resolved.paragraph.direction,
                resolved.paragraph.page_break.unwrap_or(false),
                resolved.name,
                resolved.master,
            ),
            None => (
                TextProps::default(),
                ParagraphAlignment::default(),
                None,
                false,
                None,
                None,
            ),
        };
        let label = label
            .map(|label| label.replace("_20_", " "))
            .filter(|label| heading.is_none() && !GENERIC_STYLES.contains(&label.as_str()));
        let list = item.filter(|_| heading.is_none());
        self.paras.push(Para {
            heading,
            name: label,
            alignment,
            direction,
            page_break,
            list,
            number,
            props,
            runs: Vec::new(),
            collapsible: false,
            continuation: false,
            master,
        });
        Ok(())
    }

    fn start_span(&mut self, values: &Attributes) -> Result<(), SafetyError> {
        let base = self.current_props();
        let props = match values.get("text:style-name") {
            Some(style) => self.styles.resolve("text", style).text.over(&base),
            None => base,
        };
        if props.shifted == Some(true) {
            self.counts.record(Omission::Formatting);
        }
        self.package
            .hold(size_of::<TextProps>() + props.font.as_ref().map_or(0, String::len))?;
        self.spans.push(props);
        Ok(())
    }

    fn current_props(&self) -> TextProps {
        self.spans
            .last()
            .cloned()
            .or_else(|| self.paras.last().map(|para| para.props.clone()))
            .unwrap_or_default()
    }

    fn link(&mut self, values: &Attributes) -> Option<Link> {
        let href = values.get("xlink:href")?.trim();
        if href.is_empty() {
            return None;
        }
        if href.starts_with('#') {
            return is_same_document_fragment(href).then(|| Link {
                target: href.to_owned(),
                title: None,
            });
        }
        if is_inert_hyperlink_target(href) {
            return Some(Link {
                target: href.to_owned(),
                title: values.get("office:title").cloned(),
            });
        }
        self.counts.record(Omission::UnsafeLink);
        None
    }

    fn start_list(&mut self, values: &Attributes) {
        let depth = self.lists.len();
        let style = values
            .get("text:style-name")
            .cloned()
            .or_else(|| self.lists.last().cloned().flatten());
        let continues = values.get("text:continue-numbering").map(String::as_str) == Some("true")
            || values.contains_key("text:continue-list");
        let wrapped = self.pending_item.take().is_some()
            && matches!(self.counters_before.get(depth - 1), Some(Some(_)));
        if wrapped {
            self.counters = std::mem::take(&mut self.counters_before);
        } else if !continues {
            self.counters.truncate(depth);
        }
        self.lists.push(style);
    }

    fn start_item(&mut self, values: &Attributes) {
        let Some(style) = self.lists.last().cloned() else {
            return;
        };
        let depth = self.lists.len() - 1;
        let level = depth.min(LAST_LIST_LEVEL);
        while self.counters.len() <= depth {
            self.counters.push(None);
        }
        self.counters_before.clone_from(&self.counters);
        self.counters.truncate(depth + 1);
        self.item_start = values
            .get("text:start-value")
            .and_then(|value| value.parse::<u32>().ok());
        let definition = style
            .as_deref()
            .and_then(|style| self.styles.list_level(style, depth))
            .cloned();
        let item = match definition {
            Some(definition) if definition.numbered => {
                let number = self.item_start.unwrap_or_else(|| {
                    self.counters[depth]
                        .map_or(definition.start, |previous| previous.saturating_add(1))
                });
                self.counters[depth] = Some(number);
                ListItem {
                    level: level as u8,
                    number: Some(number),
                    marker: format!(
                        "{}{}{}",
                        definition.prefix,
                        format_number(number, &definition.format),
                        definition.suffix
                    ),
                }
            }
            other => {
                self.counters[depth] = None;
                ListItem {
                    level: level as u8,
                    number: None,
                    marker: other
                        .map_or_else(|| "\u{2022}".to_owned(), |definition| definition.bullet),
                }
            }
        };
        self.pending_item = Some(item);
    }

    fn chapter_number(
        &mut self,
        level: usize,
        values: &Attributes,
        item_start: Option<u32>,
    ) -> Option<String> {
        if !self.paras.is_empty() || !self.frames.is_empty() {
            return None;
        }
        let styles = self.styles;
        let outline = &styles.outline;
        let definition = outline.get(&level)?;
        let start = |level: usize| outline.get(&level).map_or(1, |definition| definition.start);
        self.chapters.truncate(level);
        let counted = self.chapters.len() == level;
        for above in self.chapters.len() + 1..=level {
            self.chapters.push(start(above));
        }
        let number = &mut self.chapters[level - 1];
        if values.get("text:restart-numbering").map(String::as_str) == Some("true") {
            *number = values
                .get("text:start-value")
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(definition.start);
        } else if let Some(start) = item_start {
            *number = start;
        } else if counted {
            *number = number.saturating_add(1);
        }
        let counts = self.chapters.clone();
        self.number_text(outline, counts)
    }

    fn number_text(
        &mut self,
        levels: &BTreeMap<usize, ListLevel>,
        counts: Vec<u32>,
    ) -> Option<String> {
        let definition = levels.get(&counts.len())?;
        let display = if definition.format.is_empty() {
            1
        } else {
            definition.display.max(1)
        };
        let mut shown = String::new();
        let mut supported = true;
        for (index, count) in counts
            .iter()
            .enumerate()
            .skip(counts.len().saturating_sub(display))
        {
            let Some(above) = levels
                .get(&(index + 1))
                .filter(|above| !above.format.is_empty())
            else {
                continue;
            };
            supported &= matches!(above.format.as_str(), "1" | "a" | "A" | "i" | "I");
            if !shown.is_empty() {
                shown.push('.');
            }
            shown.push_str(&format_number(*count, &above.format));
        }
        if !supported {
            self.counts.record(Omission::NumberFormat);
        }
        let number = format!("{}{shown}{}", definition.prefix, definition.suffix);
        (!number.trim().is_empty()).then_some(number)
    }

    fn text(&mut self, text: &str) -> Result<(), SafetyError> {
        if let Some(capture) = self.capture.as_mut() {
            let limit = match capture.kind {
                CaptureKind::Binary => 48 * 1024 * 1024,
                _ => 64 * 1024,
            };
            if capture.text.len().saturating_add(text.len()) > limit {
                capture.overflow = true;
            } else {
                capture.text.push_str(text);
            }
            return Ok(());
        }
        self.add_text(text)
    }

    fn add_text(&mut self, text: &str) -> Result<(), SafetyError> {
        let Some(para) = self.paras.last() else {
            return Ok(());
        };
        let mut collapsible = para.collapsible;
        let mut output = String::new();
        for character in text.chars() {
            if matches!(character, ' ' | '\t' | '\n' | '\r') {
                if collapsible || (para.runs.is_empty() && output.is_empty()) {
                    continue;
                }
                output.push(' ');
                collapsible = true;
            } else {
                output.push(character);
                collapsible = false;
            }
        }
        if output.is_empty() {
            return Ok(());
        }
        self.append(&output, collapsible)
    }

    pub(super) fn append(&mut self, text: &str, collapsed: bool) -> Result<(), SafetyError> {
        let props = self.current_props();
        let link = self.links.last().cloned().flatten();
        let Some(para) = self.paras.last_mut() else {
            return Ok(());
        };
        let style = TextStyle {
            bold: props.bold.unwrap_or(false),
            italic: props.italic.unwrap_or(false),
            underline: props.underline.unwrap_or(false),
            strikethrough: props.strike.unwrap_or(false),
            font_family: props.font,
            font_size_half_points: props.size_half_points,
            color: props.color,
            ..TextStyle::default()
        };
        para.collapsible = collapsed;
        self.package.hold(text.len())?;
        if let Some(previous) = para.runs.last_mut() {
            if previous.style == style && previous.link == link {
                previous.text.push_str(text);
                return Ok(());
            }
        }
        let linked = link.as_ref().map_or(0, |link| {
            link.target.len() + link.title.as_ref().map_or(0, String::len)
        });
        let font = style.font_family.as_ref().map_or(0, String::len);
        self.package.hold(size_of::<Run>() + linked + font)?;
        para.runs.push(Run {
            text: text.to_owned(),
            style,
            link,
            image: None,
        });
        Ok(())
    }

    fn end_paragraph(&mut self) -> Result<(), SafetyError> {
        let Some(para) = self.paras.pop() else {
            return Ok(());
        };
        self.emit(para)
    }

    pub(super) fn mark_continuation_if_empty(&mut self) {
        if let Some(top) = self.paras.last_mut() {
            if top.runs.is_empty() {
                top.continuation = true;
            }
        }
    }

    pub(super) fn split_paragraph(&mut self) -> Result<(), SafetyError> {
        let Some(top) = self.paras.last_mut() else {
            return Ok(());
        };
        if top.runs.is_empty() && !top.page_break {
            return Ok(());
        }
        let empty = top.runs.is_empty();
        let head = Para {
            heading: top.heading.take_if(|_| !empty),
            name: top.name.clone(),
            alignment: top.alignment,
            direction: top.direction,
            page_break: std::mem::take(&mut top.page_break),
            list: top.list.take(),
            number: top.number.take_if(|_| !empty),
            props: top.props.clone(),
            runs: std::mem::take(&mut top.runs),
            collapsible: top.collapsible,
            continuation: false,
            master: top.master.take(),
        };
        top.continuation = true;
        top.collapsible = false;
        self.emit(head)
    }

    fn emit(&mut self, mut para: Para) -> Result<(), SafetyError> {
        if para.collapsible {
            if let Some(last) = para.runs.last_mut() {
                if last.text.ends_with(' ') {
                    last.text.pop();
                }
                if last.text.is_empty() {
                    para.runs.pop();
                }
            }
        }
        if para.continuation && para.runs.is_empty() && para.number.is_none() {
            return Ok(());
        }
        let joined: String = para.runs.iter().map(|run| run.text.as_str()).collect();
        let has_strong = joined.chars().any(|c| is_strong_ltr(c) || is_strong_rtl(c));
        let direction = match para.direction {
            Some(direction) => direction,
            None if has_strong => first_strong_direction(&joined),
            None => TextDirection::LeftToRight,
        };
        for run in &mut para.runs {
            if first_strong_direction(&run.text) == TextDirection::RightToLeft {
                run.style.direction = Some(TextDirection::RightToLeft);
            }
        }
        if let Some(mut number) = para.number {
            if !para.runs.is_empty() {
                number.push(' ');
            }
            para.runs.insert(
                0,
                Run {
                    text: number,
                    ..Run::default()
                },
            );
        }
        self.add_nodes(1 + para.runs.len() as u64)?;
        let names = [&para.name, &para.master].into_iter().flatten();
        self.package
            .hold(size_of::<Paragraph>() + names.map(String::len).sum::<usize>())?;
        let paragraph = Paragraph {
            style: ParagraphStyle {
                name: para.name,
                heading: para.heading,
                alignment: para.alignment,
                direction,
            },
            runs: para.runs,
            list: para.list,
            continues_item: None,
        };
        let in_cell = self.in_cell();
        let sectioned = match para.master.take() {
            Some(name) if self.at_top_level() => self.begin_master(name),
            _ => false,
        };
        if para.page_break && !in_cell && !sectioned {
            self.sink_blocks().push(DocumentBlock::PageBreak);
        }
        self.push_paragraph(paragraph);
        Ok(())
    }

    pub(super) fn current_list_level(&self) -> Option<u8> {
        self.lists
            .len()
            .checked_sub(1)
            .map(|depth| depth.min(LAST_LIST_LEVEL) as u8)
    }

    pub(super) fn sink_blocks(&mut self) -> &mut Vec<DocumentBlock> {
        let last = self.sinks.len() - 1;
        &mut self.sinks[last].blocks
    }

    pub(super) fn push_block(&mut self, block: DocumentBlock) {
        self.sink_blocks().push(block);
    }
}

fn heading_level(level: usize) -> HeadingLevel {
    match level {
        0 | 1 => HeadingLevel::Level1,
        2 => HeadingLevel::Level2,
        3 => HeadingLevel::Level3,
        4 => HeadingLevel::Level4,
        5 => HeadingLevel::Level5,
        _ => HeadingLevel::Level6,
    }
}

pub(super) fn reference_text(reference: &BytesRef<'_>) -> Option<String> {
    if let Ok(Some(character)) = reference.resolve_char_ref() {
        return Some(character.to_string());
    }
    let name: &str = reference.as_ref();
    resolve_predefined_entity(name).map(ToOwned::to_owned)
}

pub(super) fn within_model_limit(nodes: u64) -> Result<(), SafetyError> {
    if nodes > MAX_MODEL_NODES {
        return Err(SafetyError::limit(
            "odt-content",
            "document model nodes",
            nodes,
            MAX_MODEL_NODES,
        ));
    }
    Ok(())
}
