use std::collections::BTreeMap;

use super::builder::{
    growth, heap_bytes, Alignment, Builder, ListFormat, ListLevel, ListOverride, ParagraphProps,
};
use super::charset::Charset;
use super::diagnostics::Dropped;
use super::fields::hyperlink_target;
use super::lexer::{Lexer, Token};
use super::{
    RtfReadError, MAX_GROUP_DEPTH, MAX_IMAGES, MAX_IMAGE_BYTES, MAX_INFO_BYTES, MAX_LIST_LEVEL,
    MAX_OBJECTS, MAX_TOTAL_IMAGE_BYTES,
};
use crate::document_security::is_inert_hyperlink_target;
use crate::read::guard::Budget;
use crate::rich_content::docx::{SymbolField, SymbolFont};
use crate::rich_content::{
    drop_xml_invalid, CanvasSize, DocumentBlock, EmbeddedMedia, Image, Link, MediaId, Metadata,
    TextDirection, TextStyle,
};

const TWIP_EMU: i64 = 635;
const PIXEL_EMU: i64 = 9_525;
const MAX_FIELD_INSTRUCTION_BYTES: usize = 4_096;
const MAX_STYLE_NAME_BYTES: usize = 64;
const MAX_SHAPE_NAME_BYTES: usize = 16;
const MAX_FONT_NAME_BYTES: usize = 20;
const MAX_ATTACHMENT_NAME_BYTES: usize = 512;
const ATTACHMENT_PLACEHOLDER: u8 = 0xac;
const POSTSCRIPT_SYMBOL_FONTS: &[(&str, &str)] =
    &[("SymbolMT", "Symbol"), ("Wingdings-Regular", "Wingdings")];
const SYMBOL_CODE_BASE: u32 = 0xf000;

const SHAPE_GROUPS: &[&str] = &[
    "shp", "shpgrp", "shpinst", "shprslt", "sp", "sn", "sv", "pict", "shppict", "ud",
];
const SKIPPED_DESTINATIONS: &[&str] = &[
    "themedata",
    "colorschememapping",
    "latentstyles",
    "datastore",
    "xmlnstbl",
    "rsidtbl",
    "generator",
    "operator",
    "company",
    "manager",
    "category",
    "comment",
    "doccomm",
    "hlinkbase",
    "revtbl",
    "userprops",
    "fchars",
    "lchars",
    "bkmkstart",
    "bkmkend",
    "private",
    "xe",
    "tc",
    "txe",
    "rxe",
    "ftnsep",
    "ftnsepc",
    "aftnsep",
    "aftnsepc",
    "ftncn",
    "aftncn",
    "nextfile",
    "template",
    "buptim",
    "creatim",
    "revtim",
    "printim",
    "pntext",
    "listtext",
    "upr",
    "nonesttables",
    "nonshppict",
];

const CONTENTLESS_DESTINATIONS: &[&str] = &[
    "atnauthor",
    "atndate",
    "atnicn",
    "atnid",
    "atnparent",
    "atnref",
    "atntime",
    "atrfend",
    "atrfstart",
    "background",
    "datafield",
    "docvar",
    "expandedcolortbl",
    "factoidname",
    "filetbl",
    "htmltag",
    "mhtmltag",
    "mmathPr",
    "mvfmf",
    "mvfml",
    "mvtof",
    "mvtol",
    "passwordhash",
    "pgdsctbl",
    "pgptbl",
    "pnseclvl",
    "protend",
    "protstart",
    "protusertbl",
    "wgrffmtfilter",
    "writereservhash",
    "xmlattrname",
    "xmlattrvalue",
    "xmlclose",
    "xmlopen",
];

const HEADER_FOOTER_DESTINATIONS: &[&str] = &[
    "header", "headerl", "headerr", "headerf", "footer", "footerl", "footerr", "footerf",
];

const MAX_LIST_START: u32 = 32_767;

fn list_start(value: i32) -> Option<u32> {
    u32::try_from(value)
        .ok()
        .filter(|start| *start <= MAX_LIST_START)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InfoField {
    Title,
    Author,
    Subject,
    Keywords,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Body,
    Skip,
    FontTable,
    ColorTable,
    StyleSheet,
    ListTable,
    ListOverrideTable,
    LegacyList,
    Info(Option<InfoField>),
    Picture,
    FieldInstruction,
    Shape,
    ShapeName,
    ShapePicture,
    NextGraphic,
}

#[derive(Clone, Debug, Default)]
struct Chars {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    hidden: bool,
    deleted: bool,
    highlight: bool,
    right_to_left: bool,
    size: Option<u16>,
    font: Option<i32>,
    color: i32,
}

#[derive(Clone, Debug)]
struct Group {
    destination: Destination,
    chars: Chars,
    unicode_skip: usize,
    skip_pending: usize,
    link: Option<usize>,
}

struct Field {
    depth: usize,
    instruction: String,
    resolved: bool,
    link: Option<usize>,
    chars: Option<Chars>,
    has_text: bool,
}

struct UnknownGroup {
    depth: usize,
    name: String,
    has_content: bool,
}

struct ShapeResult {
    depth: usize,
    outer: ParagraphProps,
    has_text: bool,
    resumed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PictureKind {
    Png,
    Jpeg,
    Unsupported,
}

#[derive(Default)]
struct Picture {
    kind: Option<PictureKind>,
    width_twips: i32,
    height_twips: i32,
    scale_x: i32,
    scale_y: i32,
    data: Vec<u8>,
    high_nibble: Option<u8>,
}

#[derive(Default)]
struct NextGraphic {
    name: String,
    done: bool,
    width_twips: i32,
    height_twips: i32,
}

pub(super) struct Parsed {
    pub blocks: Vec<DocumentBlock>,
    pub media: BTreeMap<MediaId, EmbeddedMedia>,
    pub metadata: Metadata,
    pub dropped: Dropped,
}

pub(super) struct Parser<'a, 'r, 'f> {
    lexer: Lexer<'a>,
    resolver: Option<&'r mut super::AttachmentResolver<'f>>,
    stack: Vec<Group>,
    builder: Builder<'a>,
    charset: Charset,
    default_font: Option<i32>,
    font_charsets: BTreeMap<i32, Charset>,
    symbol_fonts: BTreeMap<i32, &'static SymbolFont>,
    font_name: String,
    colors: Vec<Option<(u8, u8, u8)>>,
    color_parts: [Option<u8>; 3],
    links: Vec<Link>,
    fields: Vec<Field>,
    media: BTreeMap<MediaId, EmbeddedMedia>,
    media_bytes: usize,
    metadata: Metadata,
    info_text: String,
    style_name: String,
    shape_name: String,
    shape_picture: bool,
    shape_result: Option<ShapeResult>,
    current_style: Option<i32>,
    current_font: i32,
    levels: Vec<ListLevel>,
    current_list: Option<i32>,
    list_depth: Option<usize>,
    list_override: ListOverride,
    picture: Picture,
    next_graphic: NextGraphic,
    skip_next_obj_replacement: bool,
    attachment_placeholder: bool,
    high_surrogate: Option<u16>,
    pending_utf8: Vec<u8>,
    dropped: Dropped,
    unknown: Option<UnknownGroup>,
    objects: usize,
    group_start: bool,
    star: bool,
    hidden_span: bool,
    deleted_span: bool,
    formatting_span: bool,
}

fn is_ignored_in(destination: Destination) -> bool {
    destination == Destination::Skip
}

impl<'a, 'r, 'f> Parser<'a, 'r, 'f> {
    pub(super) fn new(
        bytes: &'a [u8],
        resolver: Option<&'r mut super::AttachmentResolver<'f>>,
        budget: &'a Budget,
    ) -> Self {
        Self {
            lexer: Lexer::new(bytes),
            resolver,
            stack: Vec::new(),
            builder: Builder::new(budget),
            charset: Charset::Windows1252,
            default_font: None,
            font_charsets: BTreeMap::new(),
            symbol_fonts: BTreeMap::new(),
            font_name: String::new(),
            colors: Vec::new(),
            color_parts: [None; 3],
            links: Vec::new(),
            fields: Vec::new(),
            media: BTreeMap::new(),
            media_bytes: 0,
            metadata: Metadata::default(),
            info_text: String::new(),
            style_name: String::new(),
            shape_name: String::new(),
            shape_picture: false,
            shape_result: None,
            current_style: None,
            current_font: 0,
            levels: Vec::new(),
            current_list: None,
            list_depth: None,
            list_override: ListOverride::default(),
            picture: Picture::default(),
            next_graphic: NextGraphic::default(),
            skip_next_obj_replacement: false,
            attachment_placeholder: false,
            high_surrogate: None,
            pending_utf8: Vec::new(),
            dropped: Dropped::default(),
            unknown: None,
            objects: 0,
            group_start: false,
            star: false,
            hidden_span: false,
            deleted_span: false,
            formatting_span: false,
        }
    }

    fn group(&mut self) -> &mut Group {
        self.stack.last_mut().expect("the group stack is not empty")
    }

    fn destination(&self) -> Destination {
        self.stack
            .last()
            .map_or(Destination::Skip, |group| group.destination)
    }

    fn charge_object(&mut self) -> Result<(), RtfReadError> {
        self.objects += 1;
        if self.objects > MAX_OBJECTS {
            return Err(RtfReadError::LimitExceeded {
                resource: "objects",
                limit: MAX_OBJECTS,
            });
        }
        Ok(())
    }

    pub(super) fn parse(mut self) -> Result<Parsed, RtfReadError> {
        if !matches!(self.lexer.next()?, Some(Token::GroupStart)) {
            return Err(RtfReadError::NotRtf);
        }
        if !matches!(self.lexer.next()?, Some(Token::Word { name: "rtf", .. })) {
            return Err(RtfReadError::NotRtf);
        }
        self.stack.push(Group {
            destination: Destination::Body,
            chars: Chars::default(),
            unicode_skip: 1,
            skip_pending: 0,
            link: None,
        });
        while let Some(token) = self.lexer.next()? {
            if !self.pending_utf8.is_empty()
                && !matches!(token, Token::Hex(0x80..) | Token::Byte(0x80..))
            {
                self.flush_utf8()?;
            }
            if self.group().skip_pending > 0
                && !matches!(token, Token::GroupStart | Token::GroupEnd)
            {
                self.group().skip_pending -= 1;
                if !matches!(token, Token::Word { name, .. } if special_character(name).is_none()) {
                    continue;
                }
            }
            match token {
                Token::GroupStart => self.start_group()?,
                Token::GroupEnd => {
                    if self.end_group()? {
                        return self.finish();
                    }
                }
                Token::Word { name, parameter } => {
                    self.word(name, parameter)?;
                    self.group_start = false;
                }
                Token::Symbol(symbol) => {
                    if matches!(symbol, b'{' | b'}' | b'\\' | b'~' | b'_') {
                        self.mark_unknown_content();
                    }
                    self.symbol(symbol)?
                }
                Token::Hex(value) | Token::Byte(value) if self.ends_attachment(value) => {}
                Token::Hex(value) => {
                    self.mark_unknown_content();
                    self.hex(value)?
                }
                Token::Byte(value) => {
                    if !value.is_ascii_whitespace() && value != b';' {
                        self.mark_unknown_content();
                    }
                    self.byte(value)?
                }
                Token::Binary(payload) => {
                    self.mark_unknown_content();
                    self.binary(payload)?
                }
            }
        }
        Err(RtfReadError::Truncated)
    }

    fn finish(self) -> Result<Parsed, RtfReadError> {
        Ok(Parsed {
            blocks: self.builder.finish()?,
            media: self.media,
            metadata: self.metadata,
            dropped: self.dropped,
        })
    }

    fn start_group(&mut self) -> Result<(), RtfReadError> {
        if self.stack.len() >= MAX_GROUP_DEPTH {
            return Err(RtfReadError::LimitExceeded {
                resource: "group depth",
                limit: MAX_GROUP_DEPTH,
            });
        }
        self.group().skip_pending = 0;
        self.attachment_placeholder = false;
        let group = self.group().clone();
        self.stack.push(group);
        self.group_start = true;
        self.star = false;
        Ok(())
    }

    fn end_field(&mut self) -> Result<(), RtfReadError> {
        let depth = self.stack.len();
        let Some(field) = self.fields.pop_if(|field| field.depth == depth) else {
            return Ok(());
        };
        let charset = match self.charset {
            Charset::Utf8 => Charset::Windows1252,
            charset => charset,
        };
        let Some(symbol) = SymbolField::parse(&field.instruction, |byte| charset.decode(byte))
        else {
            return Ok(());
        };
        if field.has_text {
            self.dropped.fields += 1;
            return Ok(());
        }
        if let Some(chars) = field.chars {
            self.group().chars = chars;
        }
        let chars = &self.group().chars;
        let shown = !chars.hidden && !chars.deleted;
        match symbol.character {
            None if shown && self.destination() == Destination::Body => {
                self.dropped.record_symbol_field(symbol.font, symbol.code);
                Ok(())
            }
            character => self.emit(character.unwrap_or(char::REPLACEMENT_CHARACTER)),
        }
    }

    fn end_group(&mut self) -> Result<bool, RtfReadError> {
        self.end_field()?;
        let depth = self.stack.len();
        let group = self.stack.pop().expect("the group stack is not empty");
        if group.destination == Destination::FontTable {
            self.end_font_name();
        }
        self.group_start = false;
        self.star = false;
        self.attachment_placeholder = false;
        if self.list_depth == Some(depth) {
            self.list_depth = None;
            if let Some(list) = self.current_list.take() {
                self.builder
                    .lists
                    .definitions
                    .insert(list, std::mem::take(&mut self.levels));
            }
        }
        if let Some(group) = self.unknown.take_if(|group| group.depth == depth) {
            if group.has_content {
                self.dropped.record_unknown(group.name);
            }
        }
        if let Some(result) = self.shape_result.take_if(|result| result.depth == depth) {
            if result.has_text {
                self.builder.finish_paragraph(false)?;
                self.builder.resumed = result.resumed;
            }
            self.builder.props = result.outer;
        }
        let Some(parent) = self.stack.last().map(|parent| parent.destination) else {
            return Ok(true);
        };
        if group.destination != parent {
            match group.destination {
                Destination::Picture => {
                    if self.end_picture()? && parent == Destination::ShapePicture {
                        self.shape_picture = true;
                    }
                }
                Destination::NextGraphic => self.end_next_graphic()?,
                Destination::Info(Some(field)) => self.end_info(field)?,
                _ => {}
            }
        }
        Ok(false)
    }

    fn word(&mut self, name: &str, parameter: Option<i32>) -> Result<(), RtfReadError> {
        let destination = self.destination();
        if is_ignored_in(destination) {
            if name == "u" || special_character(name).is_some() {
                self.mark_unknown_content();
            }
            if self.group_start && name == "ud" {
                let outer = self.stack[self.stack.len().saturating_sub(3)].destination;
                self.group().destination = outer;
            }
            return Ok(());
        }
        if self.group_start {
            if self.enter_destination(name, destination)? {
                return Ok(());
            }
            if self.star {
                if destination == Destination::Body && !CONTENTLESS_DESTINATIONS.contains(&name) {
                    self.unknown = Some(UnknownGroup {
                        depth: self.stack.len(),
                        name: name.to_owned(),
                        has_content: false,
                    });
                }
                self.group().destination = Destination::Skip;
                return Ok(());
            }
        }
        match destination {
            Destination::Body => self.body_word(name, parameter),
            Destination::FontTable => {
                self.font_word(name, parameter);
                Ok(())
            }
            Destination::ColorTable => {
                self.color_word(name, parameter);
                Ok(())
            }
            Destination::StyleSheet => {
                self.style_word(name, parameter);
                Ok(())
            }
            Destination::ListTable => {
                self.list_word(name, parameter);
                Ok(())
            }
            Destination::ListOverrideTable => {
                self.override_word(name, parameter);
                Ok(())
            }
            Destination::LegacyList => {
                self.legacy_list_word(name, parameter);
                Ok(())
            }
            Destination::Picture => {
                self.picture_word(name, parameter);
                Ok(())
            }
            Destination::NextGraphic => {
                if matches!(name, "u" | "uc") {
                    return self.body_word(name, parameter);
                }
                self.next_graphic.done = true;
                match name {
                    "width" => self.next_graphic.width_twips = parameter.unwrap_or(0),
                    "height" => self.next_graphic.height_twips = parameter.unwrap_or(0),
                    _ => {}
                }
                Ok(())
            }
            Destination::Info(_) => match name {
                "u" | "uc" => self.body_word(name, parameter),
                _ => Ok(()),
            },
            Destination::FieldInstruction => match name {
                "u" | "uc" | "b" | "i" | "v" | "deleted" | "mvf" | "strike" | "striked" | "ul"
                | "ulnone" | "fs" | "plain" => self.body_word(name, parameter),
                _ => Ok(()),
            },
            Destination::Skip
            | Destination::Shape
            | Destination::ShapeName
            | Destination::ShapePicture => Ok(()),
        }
    }

    fn mark_unknown_content(&mut self) {
        if let Some(group) = &mut self.unknown {
            group.has_content = true;
        }
    }

    fn mark_result(&mut self) {
        if !self.group().chars.deleted {
            for field in &mut self.fields {
                field.has_text = true;
            }
        }
    }

    fn enter_destination(
        &mut self,
        name: &str,
        current: Destination,
    ) -> Result<bool, RtfReadError> {
        if matches!(name, "footnote" | "object" | "pict" | "shpinst") {
            self.mark_result();
        }
        let in_shape = matches!(
            current,
            Destination::Shape | Destination::ShapeName | Destination::ShapePicture
        );
        if in_shape && !SHAPE_GROUPS.contains(&name) {
            self.group().destination = Destination::Skip;
            return Ok(true);
        }
        let next = match name {
            "fonttbl" => Destination::FontTable,
            "colortbl" => {
                self.colors.clear();
                self.color_parts = [None; 3];
                Destination::ColorTable
            }
            "stylesheet" => Destination::StyleSheet,
            "listtable" => Destination::ListTable,
            "listoverridetable" => Destination::ListOverrideTable,
            "info" => Destination::Info(None),
            "title" if matches!(current, Destination::Info(_)) => self.begin_info(InfoField::Title),
            "author" if matches!(current, Destination::Info(_)) => {
                self.begin_info(InfoField::Author)
            }
            "subject" if matches!(current, Destination::Info(_)) => {
                self.begin_info(InfoField::Subject)
            }
            "keywords" if matches!(current, Destination::Info(_)) => {
                self.begin_info(InfoField::Keywords)
            }
            "pict" if matches!(current, Destination::Shape | Destination::ShapeName) => {
                Destination::Skip
            }
            "pict" if self.shape_result.is_some() => Destination::Skip,
            "pict" if self.group().chars.deleted => {
                self.count_deleted();
                Destination::Skip
            }
            "pict" => {
                self.picture = Picture::default();
                Destination::Picture
            }
            "NeXTGraphic" => {
                if self.group().chars.deleted {
                    self.count_deleted();
                    Destination::Skip
                } else {
                    self.charge_object()?;
                    if current == Destination::NextGraphic {
                        self.end_next_graphic()?;
                    }
                    self.next_graphic = NextGraphic::default();
                    Destination::NextGraphic
                }
            }
            "shppict" | "ud" => return Ok(true),
            "shpinst" => {
                if current != Destination::Shape {
                    self.shape_picture = false;
                }
                Destination::Shape
            }
            "shprslt" if current == Destination::Shape => Destination::Skip,
            "shprslt" if self.shape_picture && self.shape_result.is_none() && !self.star => {
                self.shape_result = Some(ShapeResult {
                    depth: self.stack.len(),
                    outer: std::mem::take(&mut self.builder.props),
                    has_text: false,
                    resumed: false,
                });
                return Ok(true);
            }
            "sn" if current == Destination::Shape => {
                self.shape_name.clear();
                Destination::ShapeName
            }
            "sv" if current == Destination::Shape => {
                if self.shape_name.eq_ignore_ascii_case("pib") {
                    Destination::ShapePicture
                } else {
                    Destination::Skip
                }
            }
            "pn" => Destination::LegacyList,
            "fldinst" => Destination::FieldInstruction,
            "fldrslt" => {
                self.resolve_field();
                return Ok(true);
            }
            "field" => {
                self.charge_object()?;
                let depth = self.stack.len();
                self.fields.push(Field {
                    depth,
                    instruction: String::new(),
                    resolved: false,
                    link: None,
                    chars: None,
                    has_text: false,
                });
                return Ok(true);
            }
            "footnote" => {
                self.dropped.footnotes += 1;
                Destination::Skip
            }
            "object" => {
                self.dropped.objects += 1;
                Destination::Skip
            }
            name if HEADER_FOOTER_DESTINATIONS.contains(&name) => {
                self.dropped.headers_footers += 1;
                Destination::Skip
            }
            name if SKIPPED_DESTINATIONS.contains(&name) => Destination::Skip,
            _ => return Ok(false),
        };
        self.group().destination = next;
        Ok(true)
    }

    fn begin_info(&mut self, field: InfoField) -> Destination {
        self.info_text.clear();
        Destination::Info(Some(field))
    }

    fn end_info(&mut self, field: InfoField) -> Result<(), RtfReadError> {
        let text = std::mem::take(&mut self.info_text);
        let text = text.trim();
        if text.is_empty() {
            return Ok(());
        }
        let (list, separators) = match field {
            InfoField::Title => {
                self.metadata.title = Some(text.to_owned());
                return Ok(());
            }
            InfoField::Subject => {
                self.metadata.subject = Some(text.to_owned());
                return Ok(());
            }
            InfoField::Author => (&mut self.metadata.authors, &[][..]),
            InfoField::Keywords => (&mut self.metadata.keywords, &[',', ';'][..]),
        };
        for entry in text.split(separators).map(str::trim) {
            if !entry.is_empty() {
                self.builder.hold(growth(list) + heap_bytes(entry))?;
                list.push(entry.to_owned());
            }
        }
        Ok(())
    }

    fn resolve_field(&mut self) {
        let Some(field) = self.fields.last_mut() else {
            return;
        };
        if field.resolved {
            let link = field.link;
            self.group().link = link;
            return;
        }
        field.resolved = true;
        let target = hyperlink_target(&field.instruction);
        let symbol = SymbolField::parse(&field.instruction, |_| None).is_some();
        match target {
            Some(target)
                if is_inert_target(&target) && !target.contains(char::REPLACEMENT_CHARACTER) =>
            {
                self.links.push(Link {
                    target,
                    title: None,
                });
                let index = self.links.len() - 1;
                self.fields.last_mut().expect("a field is open").link = Some(index);
                self.group().link = Some(index);
            }
            Some(_) => self.dropped.unsafe_links += 1,
            None if symbol => {}
            None => self.dropped.fields += 1,
        }
    }

    fn body_word(&mut self, name: &str, parameter: Option<i32>) -> Result<(), RtfReadError> {
        let on = parameter != Some(0);
        let before_result_text = self
            .shape_result
            .as_ref()
            .is_some_and(|result| !result.has_text);
        if matches!(name, "par" | "nestcell" | "sect" | "page" | "cell" | "row") {
            self.mark_result();
        }
        match name {
            "par" | "nestcell" | "sect" | "page" | "cell" | "row" if before_result_text => {}
            "par" | "sect" | "page" if self.group().chars.deleted => self.count_deleted(),
            "par" | "nestcell" => self.builder.finish_paragraph(true)?,
            "sect" => self.builder.finish_paragraph(false)?,
            "line" | "column" => self.emit('\n')?,
            "tab" => self.emit('\t')?,
            "page" => self.builder.page_break()?,
            "cell" => self.builder.end_cell()?,
            "row" => self.builder.end_row()?,
            "intbl" => self.builder.props.in_table = true,
            "pard" => self.builder.props = Default::default(),
            "plain" => self.group().chars = Chars::default(),
            "b" => self.group().chars.bold = on,
            "i" => self.group().chars.italic = on,
            "v" => self.group().chars.hidden = on,
            "deleted" | "mvf" => self.group().chars.deleted = on,
            "strike" | "striked" => self.group().chars.strike = on,
            "ulnone" => self.group().chars.underline = false,
            "ulc" => {}
            name if name.starts_with("ul") => self.group().chars.underline = on,
            "fs" => {
                self.group().chars.size = parameter
                    .and_then(|size| u16::try_from(size).ok())
                    .filter(|size| *size > 0);
            }
            "f" => self.group().chars.font = parameter,
            "cf" => self.group().chars.color = parameter.unwrap_or(0),
            "highlight" | "cb" => self.group().chars.highlight = parameter.unwrap_or(0) > 0,
            "rtlch" => self.group().chars.right_to_left = true,
            "ltrch" => self.group().chars.right_to_left = false,
            "rtlpar" => self.builder.props.right_to_left = true,
            "ltrpar" => self.builder.props.right_to_left = false,
            "ql" => self.builder.props.alignment = Alignment::Left,
            "qc" => self.builder.props.alignment = Alignment::Center,
            "qr" => self.builder.props.alignment = Alignment::Right,
            "qj" => self.builder.props.alignment = Alignment::Justify,
            "outlinelevel" => {
                self.builder.props.outline = parameter
                    .and_then(|level| u8::try_from(level).ok())
                    .filter(|level| *level < 6);
            }
            "s" => self.builder.props.style = parameter,
            "ls" => self.builder.props.list_override = parameter,
            "ilvl" => {
                self.builder.props.list_level = parameter
                    .and_then(|level| u8::try_from(level).ok())
                    .map_or(0, |level| level.min(MAX_LIST_LEVEL));
            }
            "uc" => {
                self.group().unicode_skip = parameter
                    .and_then(|count| usize::try_from(count).ok())
                    .unwrap_or(1)
                    .min(16);
            }
            "u" => self.unicode(parameter.unwrap_or(0))?,
            "deff" => self.default_font = parameter,
            "ansi" => self.charset = Charset::Windows1252,
            "mac" => self.charset = Charset::Unreadable(10_000),
            "pc" => self.charset = Charset::from_number(437),
            "pca" => self.charset = Charset::from_number(850),
            "ansicpg" => {
                self.charset = Charset::from_number(
                    parameter
                        .and_then(|page| u16::try_from(page).ok())
                        .unwrap_or(0),
                );
            }
            _ => {
                if let Some(character) = special_character(name) {
                    self.emit(character)?;
                }
            }
        }
        Ok(())
    }

    fn font_word(&mut self, name: &str, parameter: Option<i32>) {
        match (name, parameter) {
            ("f", Some(index)) => self.current_font = index,
            ("fcharset", Some(charset)) => {
                if let Some(charset) = Charset::from_font_charset(charset) {
                    self.font_charsets.insert(self.current_font, charset);
                }
            }
            ("cpg", Some(page)) => {
                let charset = Charset::from_number(u16::try_from(page).unwrap_or(0));
                self.font_charsets.insert(self.current_font, charset);
            }
            _ => {}
        }
    }

    fn font_byte(&mut self, value: u8) {
        if value == b';' {
            self.end_font_name();
        } else if self.font_name.len() < MAX_FONT_NAME_BYTES {
            self.font_name.push(char::from(value));
        }
    }

    fn end_font_name(&mut self) {
        let name = std::mem::take(&mut self.font_name);
        let name = name.trim();
        let name = POSTSCRIPT_SYMBOL_FONTS
            .iter()
            .find(|(postscript, _)| postscript.eq_ignore_ascii_case(name))
            .map_or(name, |(_, family)| family);
        if let Some(font) = SymbolFont::named(name) {
            self.symbol_fonts.insert(self.current_font, font);
        }
    }

    fn color_word(&mut self, name: &str, parameter: Option<i32>) {
        let slot = match name {
            "red" => 0,
            "green" => 1,
            "blue" => 2,
            _ => return,
        };
        self.color_parts[slot] = Some(parameter.unwrap_or(0).clamp(0, 255) as u8);
    }

    fn style_word(&mut self, name: &str, parameter: Option<i32>) {
        match (name, parameter) {
            ("s", Some(style)) => self.current_style = Some(style),
            ("outlinelevel", Some(level)) => {
                if let (Some(style), Ok(level)) = (self.current_style, u8::try_from(level)) {
                    if level < 6 {
                        self.builder.heading_styles.insert(style, level + 1);
                    }
                }
            }
            _ => {}
        }
    }

    fn list_word(&mut self, name: &str, parameter: Option<i32>) {
        match (name, parameter) {
            ("list", _) => {
                self.levels.clear();
                self.current_list = None;
                self.list_depth = Some(self.stack.len());
            }
            ("listlevel", _) => self.levels.push(ListLevel {
                format: Some(ListFormat::Bullet),
                start: 1,
            }),
            ("levelstartat", Some(start)) => {
                if let (Some(level), Some(start)) = (self.levels.last_mut(), list_start(start)) {
                    level.start = start;
                }
            }
            ("levelnfc" | "levelnfcn", Some(format)) => {
                if let Some(level) = self.levels.last_mut() {
                    level.format = match format {
                        23 => Some(ListFormat::Bullet),
                        255 => None,
                        1 => Some(ListFormat::Number("upperRoman")),
                        2 => Some(ListFormat::Number("lowerRoman")),
                        3 => Some(ListFormat::Number("upperLetter")),
                        4 => Some(ListFormat::Number("lowerLetter")),
                        _ => Some(ListFormat::Number("decimal")),
                    };
                }
            }
            ("listid", Some(id)) => self.current_list = Some(id),
            _ => {}
        }
    }

    fn override_word(&mut self, name: &str, parameter: Option<i32>) {
        match (name, parameter) {
            ("listoverride", _) => self.list_override = ListOverride::default(),
            ("listid", Some(id)) => self.list_override.list = id,
            ("lfolevel", _) => self.list_override.starts.push(None),
            ("levelstartat", Some(start)) => {
                if let Some(level) = self.list_override.starts.last_mut() {
                    *level = list_start(start);
                }
            }
            ("ls", Some(id)) => {
                let replaced = std::mem::take(&mut self.list_override);
                self.builder.lists.overrides.insert(id, replaced);
            }
            _ => {}
        }
    }

    fn legacy_list_word(&mut self, name: &str, parameter: Option<i32>) {
        let list = &mut self.builder.props.legacy_list;
        match name {
            "pnlvlblt" => *list = Some(ListFormat::Bullet),
            "pnlvlbody" if matches!(list, Some(ListFormat::Number(_))) => {}
            "pnlvlbody" | "pndec" | "pnord" | "pnordt" | "pncard" => {
                *list = Some(ListFormat::Number("decimal"));
            }
            "pnucltr" => *list = Some(ListFormat::Number("upperLetter")),
            "pnlcltr" => *list = Some(ListFormat::Number("lowerLetter")),
            "pnucrm" => *list = Some(ListFormat::Number("upperRoman")),
            "pnlcrm" => *list = Some(ListFormat::Number("lowerRoman")),
            "pnstart" => {
                self.builder.props.legacy_start = parameter.and_then(list_start);
            }
            "pnlvl" => {
                self.builder.props.list_level = parameter
                    .and_then(|level| u8::try_from(level.saturating_sub(1)).ok())
                    .map_or(0, |level| level.min(MAX_LIST_LEVEL));
            }
            _ => {}
        }
    }

    fn picture_word(&mut self, name: &str, parameter: Option<i32>) {
        match name {
            "pngblip" => self.picture.kind = Some(PictureKind::Png),
            "jpegblip" => self.picture.kind = Some(PictureKind::Jpeg),
            "emfblip" | "wmetafile" | "macpict" | "pmmetafile" | "dibitmap" | "wbitmap" => {
                self.picture.kind.get_or_insert(PictureKind::Unsupported);
            }
            "picwgoal" => self.picture.width_twips = parameter.unwrap_or(0),
            "pichgoal" => self.picture.height_twips = parameter.unwrap_or(0),
            "picscalex" => self.picture.scale_x = parameter.unwrap_or(0),
            "picscaley" => self.picture.scale_y = parameter.unwrap_or(0),
            _ => {}
        }
    }

    fn end_picture(&mut self) -> Result<bool, RtfReadError> {
        let picture = std::mem::take(&mut self.picture);
        let pushed = self.push_image(picture)?;
        if !pushed {
            self.dropped.pictures += 1;
        }
        Ok(pushed)
    }

    fn ends_attachment(&mut self, value: u8) -> bool {
        std::mem::take(&mut self.attachment_placeholder) && value == ATTACHMENT_PLACEHOLDER
    }

    fn end_next_graphic(&mut self) -> Result<(), RtfReadError> {
        let graphic = std::mem::take(&mut self.next_graphic);
        let name = graphic.name.trim();
        self.skip_next_obj_replacement = true;
        self.attachment_placeholder = true;
        let in_cell = self.builder.in_cell();
        let bytes = if name.is_empty() {
            None
        } else {
            self.resolver
                .as_mut()
                .and_then(|resolver| resolver(name, in_cell))
        };
        let pushed = match bytes.filter(|data| data.len() <= MAX_IMAGE_BYTES) {
            Some(data) => {
                let kind = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
                    PictureKind::Png
                } else {
                    PictureKind::Jpeg
                };
                self.push_image(Picture {
                    kind: Some(kind),
                    data,
                    width_twips: graphic.width_twips,
                    height_twips: graphic.height_twips,
                    ..Picture::default()
                })?
            }
            None => false,
        };
        if !pushed {
            self.dropped.attachments_omitted += 1;
        }
        Ok(())
    }

    fn push_image(&mut self, picture: Picture) -> Result<bool, RtfReadError> {
        let signature_matches = match picture.kind {
            Some(PictureKind::Png) => picture.data.starts_with(b"\x89PNG\r\n\x1a\n"),
            Some(PictureKind::Jpeg) => picture.data.starts_with(&[0xff, 0xd8, 0xff]),
            Some(PictureKind::Unsupported) | None => false,
        };
        let header = signature_matches
            .then(|| iqleb_image::read_header_from_memory(&picture.data).ok())
            .flatten();
        let Some(header) = header.filter(|_| !self.builder.in_cell()) else {
            return Ok(false);
        };
        if self.media.len() >= MAX_IMAGES {
            return Err(RtfReadError::LimitExceeded {
                resource: "pictures",
                limit: MAX_IMAGES,
            });
        }
        self.media_bytes += picture.data.len();
        if self.media_bytes > MAX_TOTAL_IMAGE_BYTES {
            return Err(RtfReadError::LimitExceeded {
                resource: "picture bytes",
                limit: MAX_TOTAL_IMAGE_BYTES,
            });
        }
        let id = MediaId(format!("rtf-image-{}", self.media.len() + 1));
        let extent = |goal: i32, scale: i32, pixels: u32| {
            if goal > 0 {
                i64::from(goal) * TWIP_EMU * i64::from(if scale > 0 { scale } else { 100 }) / 100
            } else {
                i64::from(pixels) * PIXEL_EMU
            }
        };
        let size = Some(CanvasSize {
            width_emu: extent(picture.width_twips, picture.scale_x, header.width).max(1),
            height_emu: extent(picture.height_twips, picture.scale_y, header.height).max(1),
        });
        let media_type = if picture.kind == Some(PictureKind::Png) {
            "image/png"
        } else {
            "image/jpeg"
        };
        self.media.insert(
            id.clone(),
            EmbeddedMedia {
                media_type: media_type.to_owned(),
                bytes: picture.data,
            },
        );
        self.builder.queue_block(DocumentBlock::Image(Image {
            media: id,
            alt_text: None,
            description: None,
            size,
            flip_horizontal: false,
            flip_vertical: false,
            rotation_degrees: 0,
        }));
        Ok(true)
    }

    fn binary(&mut self, payload: &[u8]) -> Result<(), RtfReadError> {
        if self.destination() == Destination::Picture {
            self.picture_bytes(payload)?;
        }
        Ok(())
    }

    fn picture_bytes(&mut self, bytes: &[u8]) -> Result<(), RtfReadError> {
        if self.picture.data.len() + bytes.len() > MAX_IMAGE_BYTES {
            return Err(RtfReadError::LimitExceeded {
                resource: "picture bytes",
                limit: MAX_IMAGE_BYTES,
            });
        }
        self.picture.data.extend_from_slice(bytes);
        Ok(())
    }

    fn symbol(&mut self, symbol: u8) -> Result<(), RtfReadError> {
        if symbol == b'*' {
            self.star = self.group_start;
            return Ok(());
        }
        self.group_start = false;
        match symbol {
            b'\\' | b'{' | b'}' => self.decoded(symbol),
            b'~' => self.text_char('\u{a0}'),
            b'_' => self.text_char('\u{2011}'),
            _ => Ok(()),
        }
    }

    fn byte(&mut self, value: u8) -> Result<(), RtfReadError> {
        self.group_start = false;
        match self.destination() {
            Destination::Body
            | Destination::Info(Some(_))
            | Destination::FieldInstruction
            | Destination::NextGraphic => self.decoded(value),
            Destination::FontTable => {
                self.font_byte(value);
                Ok(())
            }
            Destination::ColorTable => {
                if value == b';' {
                    let [red, green, blue] = std::mem::take(&mut self.color_parts);
                    let color = (red.is_some() || green.is_some() || blue.is_some())
                        .then(|| (red.unwrap_or(0), green.unwrap_or(0), blue.unwrap_or(0)));
                    self.builder.hold(growth(&self.colors))?;
                    self.colors.push(color);
                }
                Ok(())
            }
            Destination::StyleSheet => {
                self.style_byte(value);
                Ok(())
            }
            Destination::ShapeName => {
                if self.shape_name.len() < MAX_SHAPE_NAME_BYTES && value.is_ascii() {
                    self.shape_name.push(char::from(value));
                }
                Ok(())
            }
            Destination::Picture => {
                let nibble = char::from(value).to_digit(16).map(|digit| digit as u8);
                match (nibble, self.picture.high_nibble) {
                    (Some(low), Some(high)) => {
                        self.picture.high_nibble = None;
                        self.picture_bytes(&[(high << 4) | low])
                    }
                    (Some(high), None) => {
                        self.picture.high_nibble = Some(high);
                        Ok(())
                    }
                    (None, _) => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }

    fn style_byte(&mut self, value: u8) {
        if value != b';' {
            if self.style_name.len() < MAX_STYLE_NAME_BYTES && value.is_ascii() {
                self.style_name.push(char::from(value));
            }
            return;
        }
        let name = std::mem::take(&mut self.style_name)
            .trim()
            .to_ascii_lowercase();
        if let (Some(style), Some(level)) = (
            self.current_style.take(),
            name.strip_prefix("heading ")
                .and_then(|level| level.parse::<u8>().ok()),
        ) {
            if (1..=6).contains(&level) {
                self.builder.heading_styles.entry(style).or_insert(level);
            }
        }
    }

    fn hex(&mut self, value: u8) -> Result<(), RtfReadError> {
        self.group_start = false;
        if self.destination() == Destination::FontTable {
            self.font_byte(u8::MAX);
        }
        if matches!(
            self.destination(),
            Destination::Body
                | Destination::Info(Some(_))
                | Destination::FieldInstruction
                | Destination::NextGraphic
        ) {
            self.decoded(value)?;
        }
        Ok(())
    }

    fn active_font(&mut self) -> Option<i32> {
        self.group().chars.font.or(self.default_font)
    }

    fn symbol_font(&mut self) -> Option<&'static SymbolFont> {
        let font = self.active_font()?;
        self.symbol_fonts.get(&font).copied()
    }

    fn active_charset(&mut self) -> Charset {
        self.active_font()
            .and_then(|font| self.font_charsets.get(&font).copied())
            .unwrap_or(self.charset)
    }

    fn decoded(&mut self, value: u8) -> Result<(), RtfReadError> {
        if value >= 0x20 && self.destination() == Destination::Body && self.symbol_font().is_some()
        {
            let code = SYMBOL_CODE_BASE + u32::from(value);
            return self.text_char(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        let charset = match self.destination() {
            Destination::NextGraphic => Charset::Utf8,
            _ => self.active_charset(),
        };
        match charset {
            Charset::Utf8 if value >= 0x80 => {
                self.pending_utf8.push(value);
                Ok(())
            }
            Charset::Unreadable(_)
                if value >= 0x80 && self.destination() == Destination::FieldInstruction =>
            {
                self.text_char(char::REPLACEMENT_CHARACTER)
            }
            Charset::Unreadable(page) if value >= 0x80 => {
                Err(RtfReadError::UnreadableCodePage { page })
            }
            charset => {
                let character = charset.decode(value).unwrap_or(char::REPLACEMENT_CHARACTER);
                self.text_char(character)
            }
        }
    }

    fn flush_utf8(&mut self) -> Result<(), RtfReadError> {
        let bytes = std::mem::take(&mut self.pending_utf8);
        if self.destination() == Destination::NextGraphic && std::str::from_utf8(&bytes).is_err() {
            let charset = self.active_charset();
            for byte in bytes {
                let character = charset.decode(byte).unwrap_or(char::REPLACEMENT_CHARACTER);
                self.text_char(character)?;
            }
            return Ok(());
        }
        for character in String::from_utf8_lossy(&bytes).chars() {
            self.text_char(character)?;
        }
        Ok(())
    }

    fn unicode(&mut self, value: i32) -> Result<(), RtfReadError> {
        let unit = u16::try_from(value.rem_euclid(65_536)).expect("remainder fits in u16");
        let skip = self.group().unicode_skip;
        self.group().skip_pending = skip;
        match (self.high_surrogate.take(), unit) {
            (Some(high), 0xdc00..=0xdfff) => {
                let code =
                    0x1_0000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(unit) - 0xdc00);
                self.text_char(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER))
            }
            (high, 0xd800..=0xdbff) => {
                if high.is_some() {
                    self.text_char(char::REPLACEMENT_CHARACTER)?;
                }
                self.high_surrogate = Some(unit);
                Ok(())
            }
            (high, unit) => {
                if high.is_some() {
                    self.text_char(char::REPLACEMENT_CHARACTER)?;
                }
                let character =
                    char::from_u32(u32::from(unit)).unwrap_or(char::REPLACEMENT_CHARACTER);
                self.text_char(character)
            }
        }
    }

    fn text_char(&mut self, character: char) -> Result<(), RtfReadError> {
        if self.high_surrogate.take().is_some() {
            self.emit(char::REPLACEMENT_CHARACTER)?;
        }
        self.emit(character)
    }

    fn emit(&mut self, character: char) -> Result<(), RtfReadError> {
        match self.destination() {
            Destination::Body => self.emit_body(character),
            Destination::Info(Some(_)) => {
                if self.info_text.len() < MAX_INFO_BYTES {
                    self.info_text.push(character);
                }
                Ok(())
            }
            Destination::NextGraphic => {
                if !self.next_graphic.done
                    && self.next_graphic.name.len() + character.len_utf8()
                        <= MAX_ATTACHMENT_NAME_BYTES
                {
                    self.next_graphic.name.push(character);
                }
                Ok(())
            }
            Destination::FieldInstruction => {
                let chars = self.group().chars.clone();
                if let Some(field) = self.fields.last_mut() {
                    field.chars.get_or_insert(chars);
                    if field.instruction.len() < MAX_FIELD_INSTRUCTION_BYTES {
                        field.instruction.push(character);
                    } else if !field.instruction.ends_with(char::REPLACEMENT_CHARACTER) {
                        field.instruction.push(char::REPLACEMENT_CHARACTER);
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn count_deleted(&mut self) {
        if !self.deleted_span {
            self.dropped.deleted_text += 1;
        }
        self.deleted_span = true;
    }

    fn emit_body(&mut self, character: char) -> Result<(), RtfReadError> {
        if self.skip_next_obj_replacement {
            self.skip_next_obj_replacement = false;
            if character == '\u{fffc}' {
                return Ok(());
            }
        }
        let group = self.group().clone();
        self.mark_result();
        if group.chars.deleted {
            self.count_deleted();
            return Ok(());
        }
        self.deleted_span = false;
        if group.chars.hidden {
            if !self.hidden_span {
                self.dropped.hidden_text += 1;
            }
            self.hidden_span = true;
            return Ok(());
        }
        self.hidden_span = false;
        let character = match self.symbol_font() {
            Some(font) if ('\u{f020}'..='\u{f0ff}').contains(&character) => {
                let Some(shown) = font.character(u32::from(character)) else {
                    self.dropped.unmapped_symbols += 1;
                    return Ok(());
                };
                shown
            }
            _ => character,
        };
        let mut buffer = [0; 4];
        let text = character.encode_utf8(&mut buffer);
        let (text, controls) = drop_xml_invalid(text);
        self.dropped.record_controls(&controls);
        if text.is_empty() {
            return Ok(());
        }
        if let Some(result) = self.shape_result.as_mut().filter(|result| !result.has_text) {
            if character.is_whitespace() {
                return Ok(());
            }
            result.has_text = true;
            let props = std::mem::replace(&mut self.builder.props, result.outer.clone());
            result.resumed = self.builder.interrupt_paragraph()?;
            self.builder.props = props;
        }
        let chars = &group.chars;
        let colored = self
            .colors
            .get(usize::try_from(chars.color).unwrap_or(0))
            .copied()
            .flatten()
            .is_some_and(|color| chars.color > 0 && color != (0, 0, 0));
        let default_font = self.default_font.unwrap_or(0);
        let affected =
            chars.highlight || colored || chars.font.is_some_and(|font| font != default_font);
        if affected && !self.formatting_span {
            self.dropped.text_formatting += 1;
        }
        self.formatting_span = affected;
        let style = TextStyle {
            bold: chars.bold,
            italic: chars.italic,
            underline: chars.underline,
            strikethrough: chars.strike,
            font_size_half_points: chars.size,
            direction: chars.right_to_left.then_some(TextDirection::RightToLeft),
            ..TextStyle::default()
        };
        let link = group.link.map(|index| &self.links[index]);
        self.builder.push_text(&text, &style, link)
    }
}

fn is_inert_target(target: &str) -> bool {
    match target.strip_prefix('#') {
        Some(_) => super::super::model::is_same_document_fragment(target),
        None => is_inert_hyperlink_target(target),
    }
}

fn special_character(name: &str) -> Option<char> {
    Some(match name {
        "emdash" => '\u{2014}',
        "endash" => '\u{2013}',
        "emspace" => '\u{2003}',
        "enspace" => '\u{2002}',
        "qmspace" => '\u{2005}',
        "bullet" => '\u{2022}',
        "lquote" => '\u{2018}',
        "rquote" => '\u{2019}',
        "ldblquote" => '\u{201c}',
        "rdblquote" => '\u{201d}',
        "zwj" => '\u{200d}',
        "zwnj" => '\u{200c}',
        "ltrmark" => '\u{200e}',
        "rtlmark" => '\u{200f}',
        _ => return None,
    })
}
