use std::collections::BTreeMap;

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::reader::Reader;

use crate::document_security::{
    is_inert_hyperlink_target, xhtml_entity, SafetyCode, SafetyError, WorkControl,
};

use super::super::bidi::{first_strong_direction, is_strong_ltr, is_strong_rtl};
use super::super::epub::content::{display_size, is_rtl_language};
use super::super::html::collapse_spaces;
use super::super::{
    CanvasSize, DocumentBlock, EmbeddedMedia, HeadingLevel, Image, Link, MediaId, Metadata,
    Paragraph, ParagraphStyle, Run, SimpleTable, TableCell, TableRow, TextDirection, TextStyle,
};
use super::binary::{Binaries, Binary};
use super::omission::{Counts, Omission};
use super::xml::{attribute, local_name, xml_error};
use super::PART;

pub(super) const MAX_MODEL_NODES: u64 = 500_000;
const MAX_RETAINED_MEDIA_BYTES: u64 = 64 * 1024 * 1024;
const MAX_REFERENCE_BYTES: u64 = 64 * 1024 * 1024;
const QUOTE_STYLE: &str = "Quote";
const QUOTES: [&str; 4] = ["poem", "epigraph", "cite", "annotation"];
const FIELDS: [&str; 8] = [
    "book-title",
    "first-name",
    "middle-name",
    "last-name",
    "nickname",
    "lang",
    "keywords",
    "p",
];
const BLOCKS: [&str; 16] = [
    "body",
    "section",
    "title",
    "p",
    "v",
    "subtitle",
    "text-author",
    "date",
    "stanza",
    "poem",
    "epigraph",
    "cite",
    "annotation",
    "empty-line",
    "table",
    "tr",
];

#[cfg(test)]
thread_local! {
    pub(super) static CELLS_BUILT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn push_cell(cells: &mut Vec<TableCell>, paragraphs: Vec<Paragraph>) {
    #[cfg(test)]
    CELLS_BUILT.with(|built| built.set(built.get() + 1));
    cells.push(TableCell { paragraphs });
}

pub(super) struct Book {
    pub(super) metadata: Metadata,
    pub(super) media: BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) blocks: Vec<DocumentBlock>,
    pub(super) counts: Counts,
}

#[derive(Default)]
struct Author {
    first: String,
    middle: String,
    last: String,
    nickname: String,
}

impl Author {
    fn name(&self) -> Option<String> {
        let full = [&self.first, &self.middle, &self.last]
            .into_iter()
            .map(|part| part.trim())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let name = if full.is_empty() {
            self.nickname.trim().to_owned()
        } else {
            full
        };
        (!name.is_empty()).then_some(name)
    }
}

#[derive(Default)]
struct TableState {
    rows: Vec<TableRow>,
    row: Vec<TableCell>,
    cell: Option<Vec<Paragraph>>,
    extra_cells: usize,
    cells: u64,
}

struct OpenLink {
    id: u64,
    link: Option<Link>,
}

struct Para {
    heading: Option<HeadingLevel>,
    quote: bool,
    runs: Vec<Run>,
    last_link: u64,
}

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn steps(count: usize) {
    STEPS.with(|steps| steps.set(steps.get() + count as u64));
}

#[cfg(test)]
mod append_tests;

pub(super) struct Converter<'a> {
    control: &'a WorkControl,
    binaries: Binaries,
    pictures: BTreeMap<String, Result<(MediaId, CanvasSize), Omission>>,
    retained_bytes: u64,
    book: Book,
    stack: Vec<String>,
    field: String,
    author: Author,
    annotation: Vec<String>,
    right_to_left: bool,
    bodies: usize,
    sections: usize,
    heading: Option<Option<HeadingLevel>>,
    quotes: usize,
    bold: usize,
    italic: usize,
    code: usize,
    links: Vec<OpenLink>,
    link_count: u64,
    reference_bytes: u64,
    table: Option<TableState>,
    para: Option<Para>,
    nodes: u64,
}

impl<'a> Converter<'a> {
    pub(super) fn run(
        text: &[u8],
        binaries: Binaries,
        control: &'a WorkControl,
    ) -> Result<Book, SafetyError> {
        let mut converter = Converter {
            control,
            binaries,
            pictures: BTreeMap::new(),
            retained_bytes: 0,
            book: Book {
                metadata: Metadata::default(),
                media: BTreeMap::new(),
                blocks: Vec::new(),
                counts: Counts::default(),
            },
            stack: Vec::new(),
            field: String::new(),
            author: Author::default(),
            annotation: Vec::new(),
            right_to_left: false,
            bodies: 0,
            sections: 0,
            heading: None,
            quotes: 0,
            bold: 0,
            italic: 0,
            code: 0,
            links: Vec::new(),
            link_count: 0,
            reference_bytes: 0,
            table: None,
            para: None,
            nodes: 0,
        };
        if converter.binaries.over_limit > 0 {
            converter
                .book
                .counts
                .record_many(Omission::ImageTooLarge, converter.binaries.over_limit);
        }
        converter.read(text)?;
        converter.flush()?;
        if !converter.annotation.is_empty() {
            converter.book.metadata.description = Some(converter.annotation.join("\n"));
        }
        Ok(converter.book)
    }

    fn read(&mut self, text: &[u8]) -> Result<(), SafetyError> {
        let mut reader = Reader::from_reader(text);
        let mut buffer = Vec::new();
        loop {
            self.control.checkpoint()?;
            match reader.read_event_into(&mut buffer).map_err(xml_error)? {
                Event::Start(element) => self.open(&element)?,
                Event::Empty(element) => {
                    self.open(&element)?;
                    self.close()?;
                }
                Event::End(_) => self.close()?,
                Event::Text(content) => self.text(&content)?,
                Event::CData(content) => self.text(&content)?,
                Event::GeneralRef(reference) => {
                    if let Some(value) = reference_text(&reference) {
                        self.text(&value)?;
                    }
                }
                Event::Eof => return Ok(()),
                _ => {}
            }
            buffer.clear();
        }
    }

    fn inside(&self, name: &str) -> bool {
        self.stack.iter().any(|open| open == name)
    }

    fn open(&mut self, element: &BytesStart<'_>) -> Result<(), SafetyError> {
        let name = local_name(element);
        if self.stack.is_empty() && name != "FictionBook" {
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "fb2-root",
                PART,
                format!("the root element is '{name}', not FictionBook"),
            ));
        }
        if self.inside("description") {
            self.open_description(&name, element)?;
        } else if self.inside("body") || name == "body" {
            self.open_body(&name, element)?;
        }
        self.stack.push(name);
        Ok(())
    }

    fn open_description(
        &mut self,
        name: &str,
        element: &BytesStart<'_>,
    ) -> Result<(), SafetyError> {
        if !self.inside("title-info") {
            return Ok(());
        }
        match name {
            _ if FIELDS.contains(&name) => self.field.clear(),
            "author" => self.author = Author::default(),
            "image" if self.inside("coverpage") => {
                let href = attribute(element, "href")?;
                self.image(href.as_deref())?;
            }
            _ => {}
        }
        Ok(())
    }

    fn open_body(&mut self, name: &str, element: &BytesStart<'_>) -> Result<(), SafetyError> {
        if BLOCKS.contains(&name) || name == "td" || name == "th" {
            if !(name == "p" && self.heading.is_some()) {
                self.flush()?;
            } else if self.para.as_ref().is_some_and(|para| !para.runs.is_empty()) {
                self.append(" ")?;
            }
        }
        if QUOTES.contains(&name) {
            self.quotes += 1;
        }
        match name {
            "body" => {
                self.bodies += 1;
                let notes = self.bodies > 1
                    || attribute(element, "name")?.is_some_and(|value| {
                        matches!(value.as_str(), "notes" | "comments" | "footnotes")
                    });
                if notes {
                    self.book.counts.record(Omission::Notes);
                    if !self.book.blocks.is_empty() {
                        self.book.blocks.push(DocumentBlock::PageBreak);
                    }
                }
            }
            "section" => self.sections += 1,
            "title" => {
                let level = match self.stack.last().map(String::as_str) {
                    Some("body") => Some(HeadingLevel::Level1),
                    Some("section") => Some(heading_level(self.sections)),
                    _ => None,
                };
                if level.is_none() {
                    self.bold += 1;
                }
                self.heading = Some(level);
            }
            "subtitle" | "strong" => self.bold += 1,
            "emphasis" | "text-author" => self.italic += 1,
            "code" => self.code += 1,
            "strikethrough" | "sub" | "sup" => self.book.counts.record(Omission::Formatting),
            "a" => {
                let link = self.link(element)?;
                self.link_count += 1;
                self.links.push(OpenLink {
                    id: self.link_count,
                    link,
                });
            }
            "image" => {
                let href = attribute(element, "href")?;
                self.image(href.as_deref())?;
            }
            "table" => self.table = Some(TableState::default()),
            "tr" => self.finish_row(),
            "td" | "th" => {
                if name == "th" {
                    self.bold += 1;
                }
                self.start_cell(element)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), SafetyError> {
        let Some(name) = self.stack.pop() else {
            return Err(xml_error("an element closes that was never opened"));
        };
        if self.inside("description") {
            self.close_description(&name);
            return Ok(());
        }
        if !(self.inside("body") || name == "body") {
            return Ok(());
        }
        if (BLOCKS.contains(&name.as_str()) || name == "td" || name == "th")
            && !(name == "p" && self.heading.is_some())
        {
            self.flush()?;
        }
        if QUOTES.contains(&name.as_str()) {
            self.quotes = self.quotes.saturating_sub(1);
        }
        match name.as_str() {
            "section" => self.sections = self.sections.saturating_sub(1),
            "title" => {
                if self.heading == Some(None) {
                    self.bold = self.bold.saturating_sub(1);
                }
                self.heading = None;
            }
            "subtitle" | "strong" => self.bold = self.bold.saturating_sub(1),
            "emphasis" | "text-author" => self.italic = self.italic.saturating_sub(1),
            "code" => self.code = self.code.saturating_sub(1),
            "a" => {
                self.links.pop();
            }
            "td" | "th" => {
                if name == "th" {
                    self.bold = self.bold.saturating_sub(1);
                }
                self.finish_cell()?;
            }
            "tr" => self.finish_row(),
            "table" => self.finish_table()?,
            _ => {}
        }
        Ok(())
    }

    fn close_description(&mut self, name: &str) {
        if !self.inside("title-info") {
            return;
        }
        if name == "author" && self.stack.last().map(String::as_str) == Some("title-info") {
            self.book.metadata.authors.extend(self.author.name());
        }
        if !FIELDS.contains(&name) || (name == "p" && !self.inside("annotation")) {
            return;
        }
        let value = std::mem::take(&mut self.field).trim().to_owned();
        #[cfg(test)]
        steps(value.len());
        let metadata = &mut self.book.metadata;
        match name {
            "book-title" if !value.is_empty() => metadata.title = Some(value),
            "first-name" => self.author.first = value,
            "middle-name" => self.author.middle = value,
            "last-name" => self.author.last = value,
            "nickname" => self.author.nickname = value,
            "lang" if !value.is_empty() => {
                self.right_to_left = is_rtl_language(&value);
                metadata.language = Some(value);
            }
            "keywords" => metadata.keywords.extend(
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|keyword| !keyword.is_empty())
                    .map(ToOwned::to_owned),
            ),
            "p" if self.inside("annotation") && !value.is_empty() => self.annotation.push(value),
            _ => {}
        }
    }

    fn link(&mut self, element: &BytesStart<'_>) -> Result<Option<Link>, SafetyError> {
        let Some(href) = attribute(element, "href")? else {
            return Ok(None);
        };
        let href = href.trim();
        if href.starts_with('#') || href.is_empty() {
            return Ok(None);
        }
        if is_inert_hyperlink_target(href) {
            return Ok(Some(Link {
                target: href.to_owned(),
                title: None,
            }));
        }
        self.book.counts.record(Omission::UnsafeLink);
        Ok(None)
    }

    fn image(&mut self, href: Option<&str>) -> Result<(), SafetyError> {
        self.flush()?;
        let id = match href.map(str::trim) {
            None | Some("") | Some("#") => {
                self.book.counts.record(Omission::ImageMissing);
                return Ok(());
            }
            Some(href) => match href.strip_prefix('#') {
                Some(id) => id.to_owned(),
                None => {
                    self.book.counts.record(Omission::RemoteImage);
                    return Ok(());
                }
            },
        };
        if self
            .table
            .as_ref()
            .is_some_and(|table| table.cell.is_some())
        {
            self.book.counts.record(Omission::ImageInCell);
            return Ok(());
        }
        let outcome = match self.pictures.get(&id) {
            Some(known) => known.clone(),
            None => {
                let outcome = self.retain(&id);
                self.pictures.insert(id, outcome.clone());
                outcome
            }
        };
        match outcome {
            Ok((media, size)) => {
                self.add_nodes(1)?;
                self.book.blocks.push(DocumentBlock::Image(Image {
                    media,
                    alt_text: None,
                    description: None,
                    size: Some(size),
                    flip_horizontal: false,
                    flip_vertical: false,
                    rotation_degrees: 0,
                }));
            }
            Err(omission) => self.book.counts.record(omission),
        }
        Ok(())
    }

    fn retain(&mut self, id: &str) -> Result<(MediaId, CanvasSize), Omission> {
        let picture = match self.binaries.by_id.remove(id) {
            None => return Err(Omission::ImageMissing),
            Some(Binary::Unsupported) => return Err(Omission::ImageFormat),
            Some(Binary::Picture(picture)) => picture,
        };
        let total = self
            .retained_bytes
            .saturating_add(picture.bytes.len() as u64);
        if total > MAX_RETAINED_MEDIA_BYTES {
            return Err(Omission::ImageTooLarge);
        }
        self.retained_bytes = total;
        let media = MediaId(format!("fb2-image-{}", self.book.media.len() + 1));
        self.book.media.insert(
            media.clone(),
            EmbeddedMedia {
                media_type: picture.media_type.to_owned(),
                bytes: picture.bytes,
            },
        );
        Ok((media, display_size(picture.width, picture.height)))
    }

    fn start_cell(&mut self, element: &BytesStart<'_>) -> Result<(), SafetyError> {
        let span = |value: Option<String>| {
            value
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(1)
        };
        let columns = span(attribute(element, "colspan")?).clamp(1, 64);
        let rows = span(attribute(element, "rowspan")?);
        if columns > 1 || rows > 1 {
            self.book.counts.record(Omission::TableSpan);
        }
        if let Some(table) = self.table.as_mut() {
            table.cell = Some(Vec::new());
            table.extra_cells = columns - 1;
        }
        Ok(())
    }

    fn finish_cell(&mut self) -> Result<(), SafetyError> {
        let Some(table) = self.table.as_mut() else {
            return Ok(());
        };
        let Some(mut paragraphs) = table.cell.take() else {
            return Ok(());
        };
        table.cells += 1 + table.extra_cells as u64;
        within_limit(self.nodes.saturating_add(table.cells.saturating_mul(2)))?;
        if paragraphs.is_empty() {
            paragraphs.push(Paragraph::default());
        }
        push_cell(&mut table.row, paragraphs);
        for _ in 0..table.extra_cells {
            push_cell(&mut table.row, vec![Paragraph::default()]);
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
        let width = table
            .rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0);
        if width == 0 {
            return Ok(());
        }
        self.add_nodes((table.rows.len() as u64).saturating_mul(width as u64 * 2))?;
        for row in &mut table.rows {
            while row.cells.len() < width {
                push_cell(&mut row.cells, vec![Paragraph::default()]);
            }
        }
        self.book.blocks.push(DocumentBlock::Table(SimpleTable {
            rows: table.rows,
            ..SimpleTable::default()
        }));
        Ok(())
    }

    fn text(&mut self, text: &str) -> Result<(), SafetyError> {
        if self.inside("description") {
            if self.inside("title-info") {
                self.field.push_str(text);
            }
            return Ok(());
        }
        if !self.inside("body") || text.is_empty() {
            return Ok(());
        }
        let ends_open = self
            .para
            .as_ref()
            .is_none_or(|para| para.runs.last().is_none_or(|run| run.text.ends_with(' ')));
        let collapsed = collapse_spaces(text, ends_open, |character| {
            matches!(character, ' ' | '\t' | '\n' | '\r')
        });
        if collapsed.is_empty() {
            return Ok(());
        }
        self.append(&collapsed)
    }

    fn append(&mut self, text: &str) -> Result<(), SafetyError> {
        if self.para.is_none() {
            self.para = Some(Para {
                heading: self.heading.flatten(),
                quote: self.quotes > 0,
                runs: Vec::new(),
                last_link: 0,
            });
        }
        let style = TextStyle {
            name: (self.code > 0).then(|| "code".to_owned()),
            bold: self.bold > 0,
            italic: self.italic > 0,
            ..TextStyle::default()
        };
        #[cfg(test)]
        steps(1);
        let (id, link) = self
            .links
            .last()
            .map_or((0, None), |open| (open.id, open.link.as_ref()));
        let Some(para) = self.para.as_mut() else {
            return Ok(());
        };
        if let Some(previous) = para.runs.last_mut() {
            if previous.style == style
                && (para.last_link == id || same_link(previous.link.as_ref(), link))
            {
                previous.text.push_str(text);
                para.last_link = id;
                return Ok(());
            }
        }
        let bytes = link.map_or(0, |link| link.target.len());
        #[cfg(test)]
        steps(bytes);
        self.reference_bytes = self.reference_bytes.saturating_add(bytes as u64);
        if self.reference_bytes > MAX_REFERENCE_BYTES {
            return Err(SafetyError::limit(
                "fb2-content",
                "document model reference bytes",
                self.reference_bytes,
                MAX_REFERENCE_BYTES,
            ));
        }
        para.last_link = id;
        para.runs.push(Run {
            text: text.to_owned(),
            style,
            link: link.cloned(),
            image: None,
        });
        Ok(())
    }

    fn flush(&mut self) -> Result<(), SafetyError> {
        let Some(mut para) = self.para.take() else {
            return Ok(());
        };
        while let Some(run) = para.runs.last_mut() {
            run.text.truncate(run.text.trim_end_matches(' ').len());
            if !run.text.is_empty() {
                break;
            }
            para.runs.pop();
        }
        if para.runs.is_empty() {
            return Ok(());
        }
        let joined: String = para.runs.iter().map(|run| run.text.as_str()).collect();
        let has_strong = joined.chars().any(|c| is_strong_ltr(c) || is_strong_rtl(c));
        let direction = if has_strong {
            first_strong_direction(&joined)
        } else if self.right_to_left {
            TextDirection::RightToLeft
        } else {
            TextDirection::LeftToRight
        };
        for run in &mut para.runs {
            if first_strong_direction(&run.text) == TextDirection::RightToLeft {
                run.style.direction = Some(TextDirection::RightToLeft);
            }
        }
        self.add_nodes(1 + para.runs.len() as u64)?;
        let paragraph = Paragraph {
            style: ParagraphStyle {
                name: para.quote.then(|| QUOTE_STYLE.to_owned()),
                heading: para.heading,
                direction,
                ..ParagraphStyle::default()
            },
            runs: para.runs,
            list: None,
            continues_item: None,
        };
        match self.table.as_mut().and_then(|table| table.cell.as_mut()) {
            Some(cell) => cell.push(paragraph),
            None => self.book.blocks.push(DocumentBlock::Paragraph(paragraph)),
        }
        Ok(())
    }

    fn add_nodes(&mut self, count: u64) -> Result<(), SafetyError> {
        self.nodes = self.nodes.saturating_add(count);
        within_limit(self.nodes)
    }
}

fn same_link(previous: Option<&Link>, link: Option<&Link>) -> bool {
    #[cfg(test)]
    steps(link.map_or(0, |link| link.target.len()));
    previous == link
}

fn within_limit(nodes: u64) -> Result<(), SafetyError> {
    if nodes > MAX_MODEL_NODES {
        return Err(SafetyError::limit(
            "fb2-content",
            "document model nodes",
            nodes,
            MAX_MODEL_NODES,
        ));
    }
    Ok(())
}

fn heading_level(depth: usize) -> HeadingLevel {
    match depth {
        0 | 1 => HeadingLevel::Level1,
        2 => HeadingLevel::Level2,
        3 => HeadingLevel::Level3,
        4 => HeadingLevel::Level4,
        5 => HeadingLevel::Level5,
        _ => HeadingLevel::Level6,
    }
}

fn reference_text(reference: &BytesRef<'_>) -> Option<String> {
    if let Ok(Some(character)) = reference.resolve_char_ref() {
        return Some(character.to_string());
    }
    let name: &str = reference.as_ref();
    resolve_predefined_entity(name)
        .map(ToOwned::to_owned)
        .or_else(|| xhtml_entity(name))
}
