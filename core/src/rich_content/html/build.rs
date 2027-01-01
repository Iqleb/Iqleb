use std::collections::BTreeMap;

use html5ever::{local_name, ns};

use super::super::bidi::first_strong_direction;
use super::super::markdown::safe_link_target;
use super::super::model::TIGHT_PARAGRAPH_STYLE;
use super::super::{
    CanvasSize, Document, DocumentBlock, DocumentSection, EmbeddedMedia, HeadingLevel, Image, Link,
    ListItem, MediaId, Metadata, Paragraph, ParagraphStyle, Run, TextDirection, TextStyle,
};
use super::dom::{Dom, Element, NodeData, NodeId, DOCUMENT};
use super::findings::Findings;
use super::image::parse_data_image;
use super::limits::{
    MAX_DEPTH, MAX_IMAGES, MAX_LABEL_BYTES, MAX_LINK_COPY_BYTES, MAX_LINK_TARGET_BYTES,
    MAX_MEDIA_BYTES, MAX_TABLE_CELLS,
};
use super::lists::collapse_spaces;
use super::math::{linear_math, math_name, runs_together};
use super::tables::TableState;

pub(super) enum BuildError {
    Limit {
        resource: &'static str,
        limit: usize,
    },
}

#[derive(Clone, Default)]
pub(super) struct Context {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub code: bool,
    pub preserve: bool,
    pub link: Option<usize>,
    pub heading: Option<HeadingLevel>,
    pub direction: Option<TextDirection>,
}

pub(super) enum Sink {
    Blocks(Vec<DocumentBlock>),
    Cell(Vec<Paragraph>),
}

struct Open {
    runs: Vec<Run>,
    heading: Option<HeadingLevel>,
    direction: Option<TextDirection>,
    list: Option<ListItem>,
    preserve: bool,
}

pub(super) struct ListState {
    pub ordered: bool,
    pub format: &'static str,
    pub next: i64,
    pub step: i64,
}

pub(super) struct Builder<'d> {
    pub dom: &'d Dom,
    pub findings: Findings,
    pub sinks: Vec<Sink>,
    pub lists: Vec<ListState>,
    pub pending_item: Option<ListItem>,
    pub item_depth: usize,
    pub table: Option<TableState>,
    pub cell_depth: usize,
    pub flatten_depth: usize,
    pub cells_total: usize,
    metadata: Metadata,
    media: BTreeMap<MediaId, EmbeddedMedia>,
    media_bytes: usize,
    links: Vec<Link>,
    link_bytes: usize,
    paragraph: Option<Open>,
    after_equation: bool,
    title_taken: bool,
}

pub(super) fn build(dom: &Dom) -> Result<Document, BuildError> {
    let mut builder = Builder {
        dom,
        findings: Findings::default(),
        sinks: vec![Sink::Blocks(Vec::new())],
        lists: Vec::new(),
        pending_item: None,
        item_depth: 0,
        table: None,
        cell_depth: 0,
        flatten_depth: 0,
        cells_total: 0,
        metadata: Metadata::default(),
        media: BTreeMap::new(),
        media_bytes: 0,
        links: Vec::new(),
        link_bytes: 0,
        paragraph: None,
        after_equation: false,
        title_taken: false,
    };
    builder.findings.attributes_dropped = dom.attributes_dropped;
    builder.children(DOCUMENT, &Context::default(), 0)?;
    builder.flush();
    if builder.link_bytes > MAX_LINK_COPY_BYTES {
        return Err(BuildError::Limit {
            resource: "link bytes",
            limit: MAX_LINK_COPY_BYTES,
        });
    }
    let Some(Sink::Blocks(blocks)) = builder.sinks.pop() else {
        unreachable!("the root sink is a block sink");
    };
    Ok(Document {
        metadata: builder.metadata,
        media: builder.media,
        sections: vec![DocumentSection {
            blocks,
            ..DocumentSection::default()
        }],
        diagnostics: builder.findings.into_diagnostics(),
        ..Document::default()
    })
}

fn is_html_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

fn heading_level(level: u8) -> HeadingLevel {
    match level {
        1 => HeadingLevel::Level1,
        2 => HeadingLevel::Level2,
        3 => HeadingLevel::Level3,
        4 => HeadingLevel::Level4,
        5 => HeadingLevel::Level5,
        _ => HeadingLevel::Level6,
    }
}

impl<'d> Builder<'d> {
    pub(super) fn children(
        &mut self,
        id: NodeId,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        if depth > MAX_DEPTH {
            return Err(BuildError::Limit {
                resource: "nesting depth",
                limit: MAX_DEPTH,
            });
        }
        let dom = self.dom;
        for &child in &dom.nodes[id].children {
            match &dom.nodes[child].data {
                NodeData::Text(text) => self.text(text, context),
                NodeData::Element(element) => self.element(child, element, context, depth + 1)?,
                NodeData::Document | NodeData::Other => {}
            }
        }
        Ok(())
    }

    fn element(
        &mut self,
        id: NodeId,
        element: &Element,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        self.findings.event_attributes += element.event_attributes as usize;
        if element.namespace == ns!(svg) {
            if element.name == local_name!("svg") {
                self.findings.embedded += 1;
            }
            return Ok(());
        }
        let mut inner = context.clone();
        if let Some(direction) = element.attribute(&local_name!("dir")) {
            inner.direction = match direction.to_ascii_lowercase().as_str() {
                "rtl" => Some(TextDirection::RightToLeft),
                "ltr" => Some(TextDirection::LeftToRight),
                _ => None,
            };
        }
        if math_name(element) == Some("math") {
            self.math(id, &inner);
            return Ok(());
        }
        if element.namespace != ns!(html) {
            return self.children(id, &inner, depth);
        }
        match element.name {
            local_name!("script") => self.findings.scripts += 1,
            local_name!("style") => self.findings.styles += 1,
            local_name!("template") => self.findings.templates += 1,
            local_name!("iframe")
            | local_name!("frame")
            | local_name!("frameset")
            | local_name!("embed")
            | local_name!("applet")
            | local_name!("noembed")
            | local_name!("noframes") => self.findings.embedded += 1,
            local_name!("object")
            | local_name!("audio")
            | local_name!("video")
            | local_name!("canvas") => {
                self.findings.embedded += 1;
                self.children(id, &inner, depth)?;
            }
            local_name!("input") => self.findings.forms += 1,
            local_name!("form") | local_name!("select") | local_name!("button") => {
                self.findings.forms += 1;
                self.children(id, &inner, depth)?;
            }
            local_name!("textarea") => {
                self.findings.forms += 1;
                inner.preserve = true;
                self.children(id, &inner, depth)?;
            }
            local_name!("head") => self.head(id, &inner, depth)?,
            local_name!("title") => self.title(id),
            local_name!("meta") => self.meta(id, element),
            local_name!("html") => {
                if let Some(language) = element.attribute(&local_name!("lang")) {
                    self.language(language);
                }
                self.children(id, &inner, depth)?;
            }
            local_name!("br") => self.line_break(),
            local_name!("hr") => {
                self.flush();
                self.findings.thematic_break = true;
            }
            local_name!("img") => self.image(element, &inner),
            local_name!("a") => {
                inner.link = self.link(element);
                self.children(id, &inner, depth)?;
            }
            local_name!("b") | local_name!("strong") => {
                inner.bold = true;
                self.children(id, &inner, depth)?;
            }
            local_name!("i")
            | local_name!("em")
            | local_name!("cite")
            | local_name!("dfn")
            | local_name!("var") => {
                inner.italic = true;
                self.children(id, &inner, depth)?;
            }
            local_name!("u") | local_name!("ins") => {
                inner.underline = true;
                self.children(id, &inner, depth)?;
            }
            local_name!("code") | local_name!("kbd") | local_name!("samp") | local_name!("tt") => {
                inner.code = true;
                self.children(id, &inner, depth)?;
            }
            local_name!("s")
            | local_name!("strike")
            | local_name!("del")
            | local_name!("sub")
            | local_name!("sup") => {
                self.findings.formatting_plain = true;
                self.children(id, &inner, depth)?;
            }
            local_name!("h1")
            | local_name!("h2")
            | local_name!("h3")
            | local_name!("h4")
            | local_name!("h5")
            | local_name!("h6") => {
                let level = element.name.as_bytes()[1] - b'0';
                inner.heading = Some(heading_level(level));
                self.block(id, &inner, depth)?;
            }
            local_name!("pre") | local_name!("listing") | local_name!("xmp") => {
                inner.preserve = true;
                inner.code = true;
                self.findings.code_block = true;
                self.block(id, &inner, depth)?;
            }
            local_name!("blockquote") => {
                self.findings.block_quote = true;
                self.block(id, &inner, depth)?;
            }
            local_name!("dl") => {
                self.findings.definition_list = true;
                self.block(id, &inner, depth)?;
            }
            local_name!("dt") => {
                inner.bold = true;
                self.block(id, &inner, depth)?;
            }
            local_name!("ul") | local_name!("ol") | local_name!("menu") | local_name!("dir") => {
                self.list(id, element, &inner, depth)?;
            }
            local_name!("li") => self.list_item(id, element, &inner, depth)?,
            local_name!("table") => self.table(id, &inner, depth)?,
            local_name!("caption") => self.caption(id, &inner, depth)?,
            local_name!("tfoot") => self.table_footer(id, &inner, depth)?,
            local_name!("tr") => self.row(id, &inner, depth)?,
            local_name!("td") | local_name!("th") => {
                self.cell(id, element, &inner, depth)?;
            }
            local_name!("colgroup") | local_name!("col") | local_name!("datalist") => {}
            local_name!("address")
            | local_name!("article")
            | local_name!("aside")
            | local_name!("body")
            | local_name!("center")
            | local_name!("dd")
            | local_name!("details")
            | local_name!("dialog")
            | local_name!("div")
            | local_name!("fieldset")
            | local_name!("figcaption")
            | local_name!("figure")
            | local_name!("footer")
            | local_name!("header")
            | local_name!("hgroup")
            | local_name!("legend")
            | local_name!("main")
            | local_name!("nav")
            | local_name!("optgroup")
            | local_name!("option")
            | local_name!("p")
            | local_name!("section")
            | local_name!("summary") => self.block(id, &inner, depth)?,
            _ => self.children(id, &inner, depth)?,
        }
        Ok(())
    }

    pub(super) fn block(
        &mut self,
        id: NodeId,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        self.flush();
        self.children(id, context, depth)?;
        self.flush();
        Ok(())
    }

    fn head(&mut self, id: NodeId, context: &Context, depth: usize) -> Result<(), BuildError> {
        let dom = self.dom;
        for &child in &dom.nodes[id].children {
            if let NodeData::Element(element) = &dom.nodes[child].data {
                self.element(child, element, context, depth + 1)?;
            }
        }
        Ok(())
    }

    fn in_head(&self, id: NodeId) -> bool {
        self.dom.nodes[id]
            .parent
            .is_some_and(|parent| match &self.dom.nodes[parent].data {
                NodeData::Element(element) => element.is_html(&local_name!("head")),
                _ => false,
            })
    }

    fn title(&mut self, id: NodeId) {
        if self.title_taken || !self.in_head(id) {
            return;
        }
        self.title_taken = true;
        let mut text = String::new();
        for &child in &self.dom.nodes[id].children {
            if let NodeData::Text(content) = &self.dom.nodes[child].data {
                text.push_str(content);
            }
        }
        let title = self.label(&text);
        if !title.is_empty() {
            self.metadata.title = Some(title);
        }
    }

    fn meta(&mut self, id: NodeId, element: &Element) {
        if !self.in_head(id) {
            return;
        }
        let (Some(name), Some(content)) = (
            element.attribute(&local_name!("name")),
            element.attribute(&local_name!("content")),
        ) else {
            return;
        };
        let content = self.label(content);
        if content.is_empty() {
            return;
        }
        match name.trim().to_ascii_lowercase().as_str() {
            "author" if self.metadata.authors.is_empty() => self.metadata.authors.push(content),
            "description" if self.metadata.description.is_none() => {
                self.metadata.description = Some(content);
            }
            "keywords" if self.metadata.keywords.is_empty() => {
                self.metadata.keywords = content
                    .split(',')
                    .map(|keyword| keyword.trim().to_owned())
                    .filter(|keyword| !keyword.is_empty())
                    .collect();
            }
            _ => {}
        }
    }

    fn language(&mut self, language: &str) {
        let language = language.trim();
        if self.metadata.language.is_none()
            && !language.is_empty()
            && language.len() <= 35
            && language
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            self.metadata.language = Some(language.to_owned());
        }
    }

    fn label(&mut self, text: &str) -> String {
        let mut collapsed = String::new();
        let mut pending_space = false;
        for character in self.clean(text).chars() {
            if is_html_space(character) {
                pending_space = !collapsed.is_empty();
            } else {
                if std::mem::take(&mut pending_space) {
                    collapsed.push(' ');
                }
                collapsed.push(character);
            }
        }
        if collapsed.len() > MAX_LABEL_BYTES {
            let mut end = MAX_LABEL_BYTES;
            while !collapsed.is_char_boundary(end) {
                end -= 1;
            }
            collapsed.truncate(end);
        }
        collapsed
    }

    pub(super) fn clean(&mut self, text: &str) -> String {
        let (cleaned, dropped) = super::super::drop_xml_invalid(text);
        for character in dropped {
            *self
                .findings
                .dropped_controls
                .entry(character.character)
                .or_default() += character.count;
        }
        cleaned.into_owned()
    }

    fn link(&mut self, element: &Element) -> Option<usize> {
        let target = element.attribute(&local_name!("href"))?;
        let target: String = target
            .trim_matches(|c: char| c.is_ascii_control() || c == ' ')
            .chars()
            .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
            .collect();
        if target.is_empty() {
            return None;
        }
        if target.len() > MAX_LINK_TARGET_BYTES || !safe_link_target(&target) {
            self.findings.links_dropped += 1;
            return None;
        }
        let title = element
            .attribute(&local_name!("title"))
            .map(|title| self.label(title))
            .filter(|title| !title.is_empty());
        self.links.push(Link { target, title });
        Some(self.links.len() - 1)
    }

    fn image(&mut self, element: &Element, context: &Context) {
        let alt = element
            .attribute(&local_name!("alt"))
            .map(|alt| self.label(alt))
            .unwrap_or_default();
        let placed = matches!(self.sinks.last(), Some(Sink::Blocks(_)))
            && self.table.is_none()
            && self.media.len() < MAX_IMAGES;
        let data = element
            .attribute(&local_name!("src"))
            .and_then(parse_data_image)
            .filter(|image| placed && self.media_bytes + image.bytes.len() <= MAX_MEDIA_BYTES);
        let Some(data) = data else {
            self.findings.images_dropped += 1;
            if !alt.is_empty() {
                self.text(&alt, context);
            }
            return;
        };
        self.flush();
        let id = MediaId(format!("image{}", self.media.len() + 1));
        self.media_bytes += data.bytes.len();
        let description = element
            .attribute(&local_name!("title"))
            .map(|title| self.label(title))
            .filter(|title| !title.is_empty());
        self.media.insert(
            id.clone(),
            EmbeddedMedia {
                media_type: data.media_type.into(),
                bytes: data.bytes,
            },
        );
        let image = Image {
            media: id,
            alt_text: (!alt.is_empty()).then_some(alt),
            description,
            size: Some(CanvasSize {
                width_emu: data.width_emu,
                height_emu: data.height_emu,
            }),
            flip_horizontal: false,
            flip_vertical: false,
            rotation_degrees: 0,
        };
        if let Some(Sink::Blocks(blocks)) = self.sinks.last_mut() {
            blocks.push(DocumentBlock::Image(image));
        }
    }

    fn math(&mut self, id: NodeId, context: &Context) {
        let equations = self.findings.equations;
        let text = linear_math(self.dom, id, &mut self.findings);
        let has_layout = self.findings.equations > equations;
        if !text.is_empty() {
            self.after_equation |= has_layout;
            self.text(&text, context);
            self.after_equation = has_layout;
        }
    }

    fn line_break(&mut self) {
        if let Some(open) = &mut self.paragraph {
            if let Some(run) = open.runs.last_mut() {
                run.text.push('\n');
            }
        }
    }

    pub(super) fn text(&mut self, text: &str, context: &Context) {
        if self.table.is_some() && self.cell_depth == 0 && self.flatten_depth == 0 {
            return;
        }
        let mut text = self.clean(text);
        if std::mem::take(&mut self.after_equation) && self.runs_on(&text) {
            text.insert(0, ' ');
        }
        if !context.preserve && self.paragraph.is_none() && text.chars().all(is_html_space) {
            return;
        }
        let text = if context.preserve {
            text
        } else {
            self.collapse(&text)
        };
        if text.is_empty() {
            return;
        }
        self.open(context);
        let style = TextStyle {
            name: context.code.then(|| "code".to_owned()),
            bold: context.bold,
            italic: context.italic,
            underline: context.underline,
            ..TextStyle::default()
        };
        let link = context.link.map(|index| &self.links[index]);
        self.link_bytes += link.map_or(0, |link| {
            link.target.len() + link.title.as_ref().map_or(0, String::len)
        });
        let link = link
            .filter(|_| self.link_bytes <= MAX_LINK_COPY_BYTES)
            .cloned();
        let open = self
            .paragraph
            .as_mut()
            .expect("the paragraph was just opened");
        match open.runs.last_mut() {
            Some(last) if last.style == style && last.link == link => last.text.push_str(&text),
            _ => open.runs.push(Run {
                text,
                style,
                link,
                image: None,
            }),
        }
    }

    fn runs_on(&self, text: &str) -> bool {
        self.paragraph
            .as_ref()
            .and_then(|open| open.runs.last())
            .is_some_and(|run| runs_together(&run.text, text))
    }

    fn collapse(&self, text: &str) -> String {
        let previous_space = self
            .paragraph
            .as_ref()
            .and_then(|open| open.runs.last())
            .is_none_or(|run| run.text.ends_with([' ', '\n']));
        collapse_spaces(text, previous_space, is_html_space)
    }

    fn open(&mut self, context: &Context) {
        if self.paragraph.is_none() {
            self.paragraph = Some(Open {
                runs: Vec::new(),
                heading: context.heading,
                direction: context.direction,
                list: self.pending_item.take(),
                preserve: context.preserve,
            });
        }
    }

    pub(super) fn flush(&mut self) {
        let Some(mut open) = self.paragraph.take() else {
            return;
        };
        if open.preserve {
            if let Some(last) = open.runs.last_mut() {
                if last.text.ends_with('\n') {
                    last.text.pop();
                }
            }
        } else {
            while let Some(last) = open.runs.last_mut() {
                last.text
                    .truncate(last.text.trim_end_matches([' ', '\n']).len());
                if !last.text.is_empty() {
                    break;
                }
                open.runs.pop();
            }
        }
        open.runs.retain(|run| !run.text.is_empty());
        if open.runs.is_empty() {
            self.pending_item = open.list;
            return;
        }
        let text: String = open.runs.iter().map(|run| run.text.as_str()).collect();
        for run in &mut open.runs {
            if first_strong_direction(&run.text) == TextDirection::RightToLeft {
                run.style.direction = Some(TextDirection::RightToLeft);
            }
        }
        let paragraph = Paragraph {
            style: ParagraphStyle {
                name: open.list.is_some().then(|| TIGHT_PARAGRAPH_STYLE.into()),
                heading: open.heading,
                direction: open
                    .direction
                    .unwrap_or_else(|| first_strong_direction(&text)),
                ..ParagraphStyle::default()
            },
            runs: open.runs,
            list: open.list,
            continues_item: None,
        };
        match self.sinks.last_mut() {
            Some(Sink::Blocks(blocks)) => blocks.push(DocumentBlock::Paragraph(paragraph)),
            Some(Sink::Cell(paragraphs)) => paragraphs.push(paragraph),
            None => unreachable!("the root sink always exists"),
        }
    }

    pub(super) fn release_last_tight(&mut self) {
        let last = match self.sinks.last_mut() {
            Some(Sink::Blocks(blocks)) => match blocks.last_mut() {
                Some(DocumentBlock::Paragraph(paragraph)) => Some(paragraph),
                _ => None,
            },
            Some(Sink::Cell(paragraphs)) => paragraphs.last_mut(),
            None => None,
        };
        if let Some(paragraph) = last {
            if paragraph.style.name.as_deref() == Some(TIGHT_PARAGRAPH_STYLE) {
                paragraph.style.name = None;
            }
        }
    }

    pub(super) fn account_cells(&mut self, cells: usize) -> Result<(), BuildError> {
        self.cells_total = self.cells_total.saturating_add(cells);
        if self.cells_total > MAX_TABLE_CELLS {
            return Err(BuildError::Limit {
                resource: "table cells",
                limit: MAX_TABLE_CELLS,
            });
        }
        Ok(())
    }
}
