use std::collections::{BTreeMap, BTreeSet, VecDeque};

use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use crate::document_security::{is_inert_hyperlink_target, SafetyCode, SafetyError};

use super::super::bidi::{first_strong_direction, is_strong_ltr, is_strong_rtl};
use super::super::html::{collapse_spaces, marker_format, ordered_marker};
use super::super::model::TIGHT_PARAGRAPH_STYLE;
use super::super::{
    CanvasSize, DocumentBlock, EmbeddedMedia, HeadingLevel, Image, Link, ListItem, MediaId,
    Paragraph, ParagraphStyle, Run, SimpleTable, TableCell, TableRow, TextDirection, TextStyle,
};
use super::book::{malformed, Book, Omission, MAX_RETAINED_MEDIA_BYTES};
use super::package::PackageReader;
use super::path::{directory_of, resolve, Target};
use super::xml::{attribute, attributes, local_name, reference_text, xml_error};

#[cfg(test)]
thread_local! {
    pub(super) static LINK_BYTES_COPIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static LINK_BYTES_EXAMINED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static CELLS_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

const LAST_LIST_LEVEL: usize = 8;
const RTL_LANGUAGES: [&str; 12] = [
    "ar", "he", "iw", "fa", "ur", "yi", "ps", "sd", "ug", "dv", "syr", "ckb",
];

#[cfg(test)]
fn steps(count: usize) {
    STEPS.with(|steps| steps.set(steps.get() + count as u64));
}

#[cfg(test)]
mod steps_tests;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Head,
    Skip,
    Block,
    Heading(HeadingLevel),
    Pre,
    List,
    Item,
    Table,
    Footer(usize),
    Row,
    Cell,
    Link,
    Bold,
    Italic,
    Underline,
    Code,
    RubyText,
    Inline,
}

struct Frame {
    kind: Kind,
    direction: Option<TextDirection>,
    heading: Option<HeadingLevel>,
}

struct ListState {
    ordered: bool,
    format: &'static str,
    next: i64,
    step: i64,
}

#[derive(Default)]
struct TableState {
    rows: Vec<TableRow>,
    footer: Vec<TableRow>,
    row: Vec<TableCell>,
    cell: Option<Vec<Paragraph>>,
    extra_cells: usize,
    cells: u64,
}

type AnchorId = usize;

struct Para {
    heading: Option<HeadingLevel>,
    list: Option<ListItem>,
    direction: Option<TextDirection>,
    pre: bool,
    runs: Vec<Run>,
    last_anchor: Option<AnchorId>,
}

pub(super) struct Converter<'a> {
    pub(super) book: &'a mut Book,
    pub(super) package: &'a mut PackageReader,
    pub(super) obfuscated: &'a BTreeSet<String>,
    pub(super) part: &'a str,
    directory: String,
    blocks: Vec<DocumentBlock>,
    stack: Vec<Frame>,
    skip: usize,
    head_depth: usize,
    pre_depth: usize,
    bold: usize,
    italic: usize,
    underline: usize,
    code: usize,
    links: Vec<Option<(AnchorId, Link)>>,
    anchor_ids: BTreeMap<(String, Option<String>), AnchorId>,
    lists: Vec<ListState>,
    reversed_counts: VecDeque<(usize, i64)>,
    markers: Vec<Option<ListItem>>,
    table_depth: usize,
    in_footer: bool,
    table: Option<TableState>,
    para: Option<Para>,
}

pub(super) fn convert(
    book: &mut Book,
    package: &mut PackageReader,
    obfuscated: &BTreeSet<String>,
    part: &str,
    bytes: &[u8],
) -> Result<Vec<DocumentBlock>, SafetyError> {
    let mut converter = Converter {
        book,
        package,
        obfuscated,
        part,
        directory: directory_of(part).to_owned(),
        blocks: Vec::new(),
        stack: Vec::new(),
        skip: 0,
        head_depth: 0,
        pre_depth: 0,
        bold: 0,
        italic: 0,
        underline: 0,
        code: 0,
        links: Vec::new(),
        anchor_ids: BTreeMap::new(),
        lists: Vec::new(),
        reversed_counts: VecDeque::new(),
        markers: Vec::new(),
        table_depth: 0,
        in_footer: false,
        table: None,
        para: None,
    };
    converter.run(bytes)?;
    Ok(converter.blocks)
}

impl Converter<'_> {
    fn run(&mut self, bytes: &[u8]) -> Result<(), SafetyError> {
        let mut reader = Reader::from_reader(bytes);
        let mut buffer = Vec::new();
        loop {
            #[cfg(test)]
            steps(1);
            self.package.control().checkpoint()?;
            let remaining = *reader.get_ref();
            match reader.read_event_into(&mut buffer).map_err(xml_error)? {
                Event::Start(element) => {
                    if self.skip > 0 {
                        self.skip += 1;
                    } else {
                        self.open(&element, false, remaining)?;
                    }
                }
                Event::Empty(element) => {
                    if self.skip == 0 {
                        self.open(&element, true, remaining)?;
                        self.close()?;
                    }
                }
                Event::End(_) => {
                    if self.skip > 1 {
                        self.skip -= 1;
                    } else {
                        self.skip = 0;
                        self.close()?;
                    }
                }
                Event::Text(text) => self.text(&text)?,
                Event::CData(text) => self.text(&text)?,
                Event::GeneralRef(reference) => {
                    if let Some(value) = reference_text(&reference) {
                        self.text(&value)?;
                    }
                }
                Event::Eof => break,
                _ => {}
            }
            buffer.clear();
        }
        self.flush()?;
        if !self.stack.is_empty() {
            return Err(malformed(
                "epub-content",
                self.part,
                "the content document ends inside an open element",
            ));
        }
        Ok(())
    }

    fn open(
        &mut self,
        element: &BytesStart<'_>,
        empty: bool,
        remaining: &[u8],
    ) -> Result<(), SafetyError> {
        let name = local_name(element.name().as_ref()).to_ascii_lowercase();
        let values = attributes(element)?;
        let direction = self.frame_direction(&values);
        let kind = self.classify(&name, &values, remaining)?;
        match kind {
            Kind::Skip if !empty => self.skip = 1,
            Kind::Head => self.head_depth += 1,
            Kind::Pre => self.pre_depth += 1,
            Kind::Bold => self.bold += 1,
            Kind::Italic => self.italic += 1,
            Kind::Underline => self.underline += 1,
            Kind::Code => self.code += 1,
            Kind::Footer(_) => self.in_footer = true,
            Kind::RubyText => self.text_raw("(")?,
            _ => {}
        }
        let heading = match kind {
            Kind::Heading(level) => Some(level),
            _ => self.stack.last().and_then(|frame| frame.heading),
        };
        self.stack.push(Frame {
            kind,
            direction,
            heading,
        });
        Ok(())
    }

    fn classify(
        &mut self,
        name: &str,
        values: &std::collections::BTreeMap<String, String>,
        remaining: &[u8],
    ) -> Result<Kind, SafetyError> {
        let part = self.part;
        let omit = |converter: &mut Self, omission| {
            converter.book.counts.record(omission, part);
            Kind::Skip
        };
        if self.head_depth > 0 {
            return Ok(match name {
                "style" => omit(self, Omission::Style),
                "link" => {
                    if attribute(values, "rel").is_some_and(|rel| {
                        rel.split_whitespace()
                            .any(|word| word.eq_ignore_ascii_case("stylesheet"))
                    }) {
                        self.book.counts.record(Omission::Style, part);
                    }
                    Kind::Skip
                }
                "script" => omit(self, Omission::Script),
                _ => Kind::Skip,
            });
        }
        Ok(match name {
            "head" => Kind::Head,
            "script" => omit(self, Omission::Script),
            "style" => omit(self, Omission::Style),
            "svg" => omit(self, Omission::Svg),
            "math" => omit(self, Omission::Math),
            "audio" | "video" => omit(self, Omission::Media),
            "iframe" | "object" | "embed" | "applet" | "canvas" => {
                omit(self, Omission::EmbeddedObject)
            }
            "rp" | "noscript" | "template" | "case" | "datalist" => Kind::Skip,
            "input" | "button" | "select" => omit(self, Omission::Form),
            "link" => {
                if attribute(values, "rel")
                    .is_some_and(|rel| rel.eq_ignore_ascii_case("stylesheet"))
                {
                    self.book.counts.record(Omission::Style, part);
                }
                Kind::Skip
            }
            "img" => {
                self.image(values)?;
                Kind::Inline
            }
            "br" => {
                self.line_break()?;
                Kind::Inline
            }
            "hr" => {
                self.flush()?;
                Kind::Inline
            }
            "h1" => self.block(Kind::Heading(HeadingLevel::Level1))?,
            "h2" => self.block(Kind::Heading(HeadingLevel::Level2))?,
            "h3" => self.block(Kind::Heading(HeadingLevel::Level3))?,
            "h4" => self.block(Kind::Heading(HeadingLevel::Level4))?,
            "h5" => self.block(Kind::Heading(HeadingLevel::Level5))?,
            "h6" => self.block(Kind::Heading(HeadingLevel::Level6))?,
            "blockquote" => {
                self.book.counts.record(Omission::BlockQuote, part);
                self.block(Kind::Block)?
            }
            "form" => {
                self.book.counts.record(Omission::Form, part);
                self.block(Kind::Block)?
            }
            "pre" => self.block(Kind::Pre)?,
            "ul" | "ol" => {
                self.flush()?;
                let ordered = name == "ol";
                let reversed = ordered && values.contains_key("reversed");
                let next = match attribute(values, "start")
                    .and_then(|start| start.trim().parse::<i64>().ok())
                {
                    Some(start) => start,
                    None if reversed => self.direct_items(remaining)?,
                    None => 1,
                };
                self.lists.push(ListState {
                    ordered,
                    format: marker_format(attribute(values, "type")).unwrap_or("1"),
                    next,
                    step: if reversed { -1 } else { 1 },
                });
                Kind::List
            }
            "li" => {
                self.flush()?;
                let marker = self.next_marker(values);
                self.markers.push(Some(marker));
                Kind::Item
            }
            "table" => {
                self.flush()?;
                self.table_depth += 1;
                if self.table_depth == 1 {
                    self.table = Some(TableState::default());
                } else {
                    self.book.counts.record(Omission::NestedTable, part);
                }
                Kind::Table
            }
            "tfoot" if self.table_depth == 1 && !self.in_cell() && !self.in_footer => {
                self.flush()?;
                self.finish_row();
                Kind::Footer(self.table.as_ref().map_or(0, |table| table.rows.len()))
            }
            "tr" if self.table_depth == 1 => {
                self.flush()?;
                self.finish_row();
                Kind::Row
            }
            "td" | "th" if self.table_depth == 1 => {
                self.flush()?;
                self.start_cell(values);
                Kind::Cell
            }
            "tr" | "td" | "th" => self.block(Kind::Block)?,
            "a" => {
                let link = self.link(values).map(|link| (self.anchor_id(&link), link));
                self.links.push(link);
                Kind::Link
            }
            "em" | "i" | "cite" | "dfn" | "var" => Kind::Italic,
            "strong" | "b" => Kind::Bold,
            "u" | "ins" => Kind::Underline,
            "code" | "kbd" | "samp" | "tt" => Kind::Code,
            "s" | "strike" | "del" | "sup" | "sub" => {
                self.book.counts.record(Omission::TextFormatting, part);
                Kind::Inline
            }
            "rt" => Kind::RubyText,
            "p" | "div" | "section" | "article" | "main" | "header" | "footer" | "nav"
            | "aside" | "figure" | "figcaption" | "address" | "dl" | "dt" | "dd" | "caption"
            | "details" | "summary" | "fieldset" | "legend" | "center" | "hgroup" | "body"
            | "html" | "thead" | "tbody" | "tfoot" | "textarea" => self.block(Kind::Block)?,
            _ => Kind::Inline,
        })
    }

    fn block(&mut self, kind: Kind) -> Result<Kind, SafetyError> {
        self.flush()?;
        Ok(kind)
    }

    fn close(&mut self) -> Result<(), SafetyError> {
        let Some(frame) = self.stack.pop() else {
            return Err(malformed(
                "epub-content",
                self.part,
                "the content document closes an element that was never opened",
            ));
        };
        match frame.kind {
            Kind::Head => self.head_depth = self.head_depth.saturating_sub(1),
            Kind::Pre => {
                self.flush()?;
                self.pre_depth = self.pre_depth.saturating_sub(1);
            }
            Kind::Bold => self.bold = self.bold.saturating_sub(1),
            Kind::Italic => self.italic = self.italic.saturating_sub(1),
            Kind::Underline => self.underline = self.underline.saturating_sub(1),
            Kind::Code => self.code = self.code.saturating_sub(1),
            Kind::RubyText => self.text_raw(")")?,
            Kind::Link => {
                self.links.pop();
            }
            Kind::List => {
                self.flush()?;
                self.lists.pop();
            }
            Kind::Item => {
                self.flush()?;
                self.markers.pop();
            }
            Kind::Cell => {
                self.flush()?;
                self.finish_cell()?;
            }
            Kind::Footer(start) => {
                self.in_footer = false;
                self.flush()?;
                self.finish_row();
                if let Some(table) = self.table.as_mut() {
                    table.footer.extend(table.rows.drain(start..));
                }
            }
            Kind::Row => {
                self.flush()?;
                self.finish_row();
            }
            Kind::Table => {
                self.flush()?;
                if self.table_depth == 1 {
                    self.finish_table()?;
                }
                self.table_depth = self.table_depth.saturating_sub(1);
            }
            Kind::Block | Kind::Heading(_) => self.flush()?,
            Kind::Skip | Kind::Inline => {}
        }
        Ok(())
    }

    fn frame_direction(
        &self,
        values: &std::collections::BTreeMap<String, String>,
    ) -> Option<TextDirection> {
        let inherited = self.stack.last().and_then(|frame| frame.direction);
        let declared = attribute(values, "dir")
            .map(str::to_ascii_lowercase)
            .and_then(|value| match value.as_str() {
                "rtl" => Some(Some(TextDirection::RightToLeft)),
                "ltr" => Some(Some(TextDirection::LeftToRight)),
                "auto" => Some(None),
                _ => None,
            })
            .or_else(|| attribute(values, "style").and_then(css_direction).map(Some));
        if let Some(declared) = declared {
            return declared;
        }
        let language_is_rtl = attribute(values, "lang").is_some_and(is_rtl_language);
        if language_is_rtl {
            Some(TextDirection::RightToLeft)
        } else {
            inherited
        }
    }

    fn direct_items(&mut self, remaining: &[u8]) -> Result<i64, SafetyError> {
        let counts = &mut self.reversed_counts;
        while let Some((position, count)) = counts.pop_front() {
            if position == remaining.len() {
                return Ok(count);
            }
        }
        let mut reader = Reader::from_reader(remaining);
        let mut stack: Vec<Option<usize>> = Vec::new();
        loop {
            #[cfg(test)]
            steps(1);
            self.package.control().checkpoint()?;
            let position = reader.get_ref().len();
            let event = reader.read_event().map_err(xml_error)?;
            match &event {
                Event::Start(element) | Event::Empty(element) => {
                    let tag = element.name();
                    let name = local_name(tag.as_ref());
                    if name.eq_ignore_ascii_case("li") {
                        if let Some(&Some(index)) = stack.last() {
                            counts[index].1 += 1;
                        }
                    }
                    let list = (name.eq_ignore_ascii_case("ol")
                        && element
                            .attributes()
                            .flatten()
                            .any(|attr| attr.key.as_ref() == "reversed"))
                    .then(|| {
                        counts.push_back((position, 0));
                        counts.len() - 1
                    });
                    if matches!(event, Event::Start(_)) {
                        stack.push(list);
                    }
                }
                Event::End(_) => {
                    stack.pop();
                }
                Event::Eof => break,
                _ => {}
            }
            if stack.is_empty() {
                break;
            }
        }
        Ok(counts.pop_front().map_or(0, |(_, count)| count))
    }

    fn next_marker(&mut self, values: &BTreeMap<String, String>) -> ListItem {
        let depth = self.lists.len().saturating_sub(1);
        let level = depth.min(LAST_LIST_LEVEL);
        let number = self.lists.last_mut().and_then(|list| {
            list.ordered.then(|| {
                let current = values
                    .get("value")
                    .and_then(|value| value.trim().parse::<i64>().ok())
                    .unwrap_or(list.next);
                list.next = current.saturating_add(list.step);
                let current = u32::try_from(current.max(0)).unwrap_or(u32::MAX);
                let own_format = marker_format(attribute(values, "type"));
                (current, own_format.unwrap_or(list.format))
            })
        });
        ListItem {
            level: level as u8,
            number: number.map(|(number, _)| number),
            marker: number.map_or_else(
                || if level % 3 == 1 { "o" } else { "•" }.to_owned(),
                |(number, format)| ordered_marker(number, format),
            ),
        }
    }

    fn link(&mut self, values: &std::collections::BTreeMap<String, String>) -> Option<Link> {
        let href = attribute(values, "href")?.trim();
        match resolve(&self.directory, href) {
            Ok(Target::External) => {
                if is_inert_hyperlink_target(href) {
                    Some(Link {
                        target: href.to_owned(),
                        title: attribute(values, "title")
                            .filter(|title| !title.is_empty())
                            .map(ToOwned::to_owned),
                    })
                } else {
                    self.book.counts.record(Omission::UnsafeLink, self.part);
                    None
                }
            }
            _ => None,
        }
    }

    fn anchor_id(&mut self, link: &Link) -> AnchorId {
        #[cfg(test)]
        LINK_BYTES_EXAMINED.set(LINK_BYTES_EXAMINED.get() + link.target.len());
        let next = self.anchor_ids.len();
        *self
            .anchor_ids
            .entry((link.target.clone(), link.title.clone()))
            .or_insert(next)
    }

    fn in_cell(&self) -> bool {
        self.table
            .as_ref()
            .is_some_and(|table| table.cell.is_some())
    }

    fn start_cell(&mut self, values: &std::collections::BTreeMap<String, String>) {
        let span = |name: &str| {
            attribute(values, name)
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(1)
        };
        let columns = span("colspan").clamp(1, 64);
        let rows = span("rowspan");
        if columns > 1 || rows > 1 {
            self.book.counts.record(Omission::TableSpan, self.part);
        }
        if let Some(table) = self.table.as_mut() {
            table.cell = Some(Vec::new());
            table.extra_cells = columns - 1;
        }
    }

    fn finish_cell(&mut self) -> Result<(), SafetyError> {
        let Some(table) = self.table.as_mut() else {
            return Ok(());
        };
        let Some(mut paragraphs) = table.cell.take() else {
            return Ok(());
        };
        table.cells += 1 + table.extra_cells as u64;
        self.book.check_nodes(table.cells.saturating_mul(2))?;
        #[cfg(test)]
        CELLS_BUILT.set(CELLS_BUILT.get() + 1 + table.extra_cells);
        if paragraphs.is_empty() {
            paragraphs.push(Paragraph::default());
        }
        table.row.push(TableCell { paragraphs });
        for _ in 0..table.extra_cells {
            #[cfg(test)]
            steps(1);
            table.row.push(TableCell {
                paragraphs: vec![Paragraph::default()],
            });
        }
        table.extra_cells = 0;
        Ok(())
    }

    fn finish_row(&mut self) {
        if let Some(table) = self.table.as_mut() {
            if !table.row.is_empty() {
                table.rows.push(TableRow {
                    cells: std::mem::take(&mut table.row),
                });
            }
        }
    }

    fn finish_table(&mut self) -> Result<(), SafetyError> {
        self.finish_row();
        let Some(mut table) = self.table.take() else {
            return Ok(());
        };
        table.rows.append(&mut table.footer);
        let width = table
            .rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0);
        if width == 0 {
            return Ok(());
        }
        let cells = table.rows.len().saturating_mul(width) as u64;
        self.book.add_nodes(cells.saturating_mul(2))?;
        for row in &mut table.rows {
            #[cfg(test)]
            CELLS_BUILT.set(CELLS_BUILT.get() + width - row.cells.len());
            while row.cells.len() < width {
                #[cfg(test)]
                steps(1);
                row.cells.push(TableCell {
                    paragraphs: vec![Paragraph::default()],
                });
            }
        }
        self.blocks.push(DocumentBlock::Table(SimpleTable {
            rows: table.rows,
            ..SimpleTable::default()
        }));
        Ok(())
    }

    fn text(&mut self, text: &str) -> Result<(), SafetyError> {
        if self.skip > 0 || self.head_depth > 0 || text.is_empty() {
            return Ok(());
        }
        if self.pre_depth > 0 {
            return self.text_raw(text);
        }
        let ends_open = self.para.as_ref().is_none_or(|para| {
            para.runs
                .last()
                .is_none_or(|run| run.text.ends_with(' ') || run.text.ends_with('\n'))
        });
        let collapsed = collapse_spaces(text, ends_open, |character| {
            matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{0c}')
        });
        if collapsed.is_empty() {
            return Ok(());
        }
        self.append(&collapsed)
    }

    fn text_raw(&mut self, text: &str) -> Result<(), SafetyError> {
        if self.skip > 0 || self.head_depth > 0 || text.is_empty() {
            return Ok(());
        }
        self.append(text)
    }

    fn line_break(&mut self) -> Result<(), SafetyError> {
        if self.para.is_none() {
            return Ok(());
        }
        if let Some(run) = self.para.as_mut().and_then(|para| para.runs.last_mut()) {
            if self.pre_depth == 0 {
                run.text.truncate(run.text.trim_end_matches(' ').len());
            }
        }
        self.append("\n")
    }

    fn append(&mut self, text: &str) -> Result<(), SafetyError> {
        self.ensure_paragraph();
        let style = TextStyle {
            name: (self.code > 0 || self.pre_depth > 0).then(|| "code".to_owned()),
            bold: self.bold > 0,
            italic: self.italic > 0,
            underline: self.underline > 0,
            ..TextStyle::default()
        };
        let anchor = self.links.last().and_then(Option::as_ref);
        let anchor_id = anchor.map(|(id, _)| *id);
        let link = anchor.map(|(_, link)| link);
        let Some(para) = self.para.as_mut() else {
            return Ok(());
        };
        if let Some(previous) = para.runs.last_mut() {
            if previous.style == style && para.last_anchor == anchor_id {
                self.book.hold_text(text.len())?;
                previous.text.push_str(text);
                return Ok(());
            }
        }
        self.book.check_nodes(2 + para.runs.len() as u64)?;
        let link_bytes = link.map_or(0, |link| {
            link.target.len() + link.title.as_ref().map_or(0, String::len)
        });
        #[cfg(test)]
        steps(link_bytes);
        self.book.hold_text(text.len() + link_bytes)?;
        #[cfg(test)]
        LINK_BYTES_COPIED.set(LINK_BYTES_COPIED.get() + link.map_or(0, |link| link.target.len()));
        para.last_anchor = anchor_id;
        para.runs.push(Run {
            text: text.to_owned(),
            style,
            link: link.cloned(),
            image: None,
        });
        Ok(())
    }

    fn ensure_paragraph(&mut self) {
        if self.para.is_some() {
            return;
        }
        let list = self.markers.last_mut().and_then(Option::take);
        self.para = Some(Para {
            heading: self.stack.last().and_then(|frame| frame.heading),
            list,
            direction: self.stack.last().and_then(|frame| frame.direction),
            pre: self.pre_depth > 0,
            runs: Vec::new(),
            last_anchor: None,
        });
    }

    fn flush(&mut self) -> Result<(), SafetyError> {
        let Some(mut para) = self.para.take() else {
            return Ok(());
        };
        if !para.pre {
            while let Some(run) = para.runs.last_mut() {
                run.text
                    .truncate(run.text.trim_end_matches([' ', '\n']).len());
                if !run.text.is_empty() {
                    break;
                }
                para.runs.pop();
            }
        } else if let Some(run) = para.runs.last_mut() {
            if run.text.ends_with('\n') {
                run.text.pop();
            }
        }
        if para.runs.iter().all(|run| run.text.trim().is_empty()) {
            return Ok(());
        }
        let joined: String = para.runs.iter().map(|run| run.text.as_str()).collect();
        let has_strong = joined.chars().any(|c| is_strong_ltr(c) || is_strong_rtl(c));
        let direction = match para.direction {
            Some(direction) => direction,
            None if !has_strong => self
                .book
                .default_direction()
                .unwrap_or(TextDirection::LeftToRight),
            None => first_strong_direction(&joined),
        };
        for run in &mut para.runs {
            if first_strong_direction(&run.text) == TextDirection::RightToLeft {
                run.style.direction = Some(TextDirection::RightToLeft);
            }
        }
        let style = ParagraphStyle {
            name: para
                .list
                .is_some()
                .then(|| TIGHT_PARAGRAPH_STYLE.to_owned()),
            heading: para.heading,
            direction,
            ..ParagraphStyle::default()
        };
        self.book.add_nodes(1 + para.runs.len() as u64)?;
        let paragraph = Paragraph {
            style,
            runs: para.runs,
            list: para.list,
            continues_item: None,
        };
        match self.table.as_mut().and_then(|table| table.cell.as_mut()) {
            Some(cell) => cell.push(paragraph),
            None => self.blocks.push(DocumentBlock::Paragraph(paragraph)),
        }
        Ok(())
    }

    fn image(
        &mut self,
        values: &std::collections::BTreeMap<String, String>,
    ) -> Result<(), SafetyError> {
        self.flush()?;
        let part = self.part;
        let Some(source) = attribute(values, "src") else {
            self.book.counts.record(Omission::ImageMissing, part);
            return Ok(());
        };
        let target = match resolve(&self.directory, source) {
            Ok(target) => target,
            Err(_) => {
                self.book.counts.record(Omission::ImageMissing, part);
                return Ok(());
            }
        };
        let image_part = match target {
            Target::Part(image_part) => image_part,
            Target::External => {
                self.book.counts.record(Omission::RemoteImage, part);
                return Ok(());
            }
            Target::SameDocument => {
                self.book.counts.record(Omission::ImageMissing, part);
                return Ok(());
            }
        };
        if self.in_cell() {
            self.book.counts.record(Omission::ImageInCell, part);
            return Ok(());
        }
        let Some(media) = self.media(&image_part)? else {
            return Ok(());
        };
        let alt_text = attribute(values, "alt")
            .filter(|alt| !alt.trim().is_empty())
            .map(ToOwned::to_owned);
        let description = attribute(values, "title")
            .filter(|title| !title.trim().is_empty())
            .map(ToOwned::to_owned);
        self.book.add_nodes(1)?;
        self.book.hold_text(
            alt_text.as_ref().map_or(0, String::len) + description.as_ref().map_or(0, String::len),
        )?;
        let size = self.book.media_sizes.get(&media).copied();
        self.blocks.push(DocumentBlock::Image(Image {
            media,
            alt_text,
            description,
            size,
            flip_horizontal: false,
            flip_vertical: false,
            rotation_degrees: 0,
        }));
        Ok(())
    }

    fn media(&mut self, image_part: &str) -> Result<Option<MediaId>, SafetyError> {
        if let Some(known) = self.book.media_by_part.get(image_part) {
            return Ok(known.clone());
        }
        self.book.hold_text(image_part.len())?;
        let part = self.part;
        let lower = image_part.to_ascii_lowercase();
        let extension = lower
            .rsplit_once('.')
            .map_or("", |(_, extension)| extension);
        let outcome = if extension == "svg" {
            self.book.counts.record(Omission::Svg, part);
            None
        } else if !self.package.contains(image_part) {
            self.book.counts.record(Omission::ImageMissing, part);
            None
        } else if matches!(
            extension,
            "gif" | "webp" | "bmp" | "tif" | "tiff" | "avif" | "ico"
        ) {
            self.book.counts.record(Omission::ImageFormat, part);
            None
        } else if self.obfuscated.contains(image_part) {
            return Err(SafetyError::target(
                SafetyCode::Encrypted,
                "epub-drm",
                image_part,
                "an image of this EPUB is encrypted; Iqleb does not remove or circumvent DRM",
            ));
        } else {
            let bytes = self.package.read(image_part)?;
            let detected =
                if let Some((width, height)) = super::super::docx_write::png_dimensions(&bytes) {
                    Some(("image/png", u64::from(width), u64::from(height)))
                } else {
                    super::super::docx_write::jpeg_dimensions(&bytes)
                        .map(|(width, height)| ("image/jpeg", u64::from(width), u64::from(height)))
                };
            let media_type = detected.map(|(media_type, _, _)| media_type);
            match media_type {
                None => {
                    self.book.counts.record(Omission::ImageFormat, part);
                    None
                }
                Some(_)
                    if self
                        .book
                        .retained_media_bytes
                        .saturating_add(bytes.len() as u64)
                        > MAX_RETAINED_MEDIA_BYTES =>
                {
                    self.book.counts.record(Omission::ImageTooLarge, part);
                    None
                }
                Some(media_type) => {
                    self.book.retained_media_bytes += bytes.len() as u64;
                    let id = MediaId(format!("epub-image-{}", self.book.media.len() + 1));
                    if let Some((_, width, height)) = detected {
                        self.book
                            .media_sizes
                            .insert(id.clone(), display_size(width, height));
                    }
                    self.book.media.insert(
                        id.clone(),
                        EmbeddedMedia {
                            media_type: media_type.to_owned(),
                            bytes,
                        },
                    );
                    Some(id)
                }
            }
        };
        self.book
            .media_by_part
            .insert(image_part.to_owned(), outcome.clone());
        Ok(outcome)
    }
}

pub(in crate::rich_content) fn is_rtl_language(language: &str) -> bool {
    let primary = language
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    RTL_LANGUAGES.contains(&primary.as_str())
}

fn css_direction(style: &str) -> Option<TextDirection> {
    let lowered = style.to_ascii_lowercase();
    let after = lowered.split("direction").nth(1)?;
    let value = after.trim_start().strip_prefix(':')?.trim_start();
    if value.starts_with("rtl") {
        Some(TextDirection::RightToLeft)
    } else if value.starts_with("ltr") {
        Some(TextDirection::LeftToRight)
    } else {
        None
    }
}

const EMU_PER_PIXEL: u64 = 9_525;
const MAX_WIDTH_EMU: u64 = 6 * 914_400;
const MAX_HEIGHT_EMU: u64 = 8 * 914_400;

pub(in crate::rich_content) fn display_size(width: u64, height: u64) -> CanvasSize {
    let width = width.max(1).saturating_mul(EMU_PER_PIXEL);
    let height = height.max(1).saturating_mul(EMU_PER_PIXEL);
    let scaled_width = width
        .min(MAX_WIDTH_EMU)
        .min(MAX_HEIGHT_EMU.saturating_mul(width) / height);
    let scaled_height = (u128::from(scaled_width) * u128::from(height) / u128::from(width)) as u64;
    CanvasSize {
        width_emu: scaled_width.max(1) as i64,
        height_emu: scaled_height.max(1) as i64,
    }
}
