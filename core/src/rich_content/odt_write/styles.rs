use std::collections::{BTreeMap, BTreeSet};

use super::super::{
    HeadingLevel, ParagraphAlignment, ParagraphStyle, RgbColor, TextDirection, TextStyle,
};
use super::text::{escape, style_id};

pub(super) const NAMESPACES: &str =
    "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\"";

const CODE_FONT: &str = "Courier New";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TextKey {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    font: Option<String>,
    size: Option<u16>,
    color: Option<(u8, u8, u8)>,
}

impl TextKey {
    pub(super) fn of(style: &TextStyle) -> Self {
        Self {
            bold: style.bold,
            italic: style.italic,
            underline: style.underline,
            strike: style.strikethrough,
            font: style
                .font_family
                .clone()
                .or_else(|| (style.name.as_deref() == Some("code")).then(|| CODE_FONT.to_owned())),
            size: style.font_size_half_points,
            color: style
                .color
                .map(|RgbColor { red, green, blue }| (red, green, blue)),
        }
    }

    pub(super) fn is_plain(&self) -> bool {
        *self == Self::of(&TextStyle::default())
    }

    fn properties(&self) -> String {
        let mut output = String::new();
        if self.bold {
            output.push_str(" fo:font-weight=\"bold\"");
        }
        if self.italic {
            output.push_str(" fo:font-style=\"italic\"");
        }
        if self.underline {
            output.push_str(" style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"");
        }
        if self.strike {
            output.push_str(" style:text-line-through-style=\"solid\"");
        }
        if let Some(font) = &self.font {
            output.push_str(&format!(" fo:font-family=\"{}\"", escape(font)));
        }
        if let Some(size) = self.size {
            let points = f64::from(size) / 2.0;
            output.push_str(&format!(" fo:font-size=\"{points}pt\""));
        }
        if let Some((red, green, blue)) = self.color {
            output.push_str(&format!(" fo:color=\"#{red:02x}{green:02x}{blue:02x}\""));
        }
        output
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ParagraphKey {
    parent: String,
    alignment: u8,
    direction: u8,
    page_break: bool,
    master: Option<usize>,
}

pub(super) fn master_name(index: usize) -> String {
    match index {
        0 => "Standard".to_owned(),
        _ => format!("Section{}", index + 1),
    }
}

impl ParagraphKey {
    pub(super) fn of(
        style: &ParagraphStyle,
        rtl_content: bool,
        page_break: bool,
        master: Option<usize>,
    ) -> Self {
        let parent = match (&style.name, style.heading) {
            (_, Some(level)) => format!("Heading_20_{}", heading_number(level)),
            (Some(name), None) => style_id(name),
            (None, None) => "Standard".to_owned(),
        };
        let direction = match (style.direction, rtl_content) {
            (TextDirection::RightToLeft, _) => 2,
            (TextDirection::LeftToRight, true) => 1,
            (TextDirection::LeftToRight, false) => 0,
        };
        Self {
            parent,
            alignment: match style.alignment {
                ParagraphAlignment::Start => 0,
                ParagraphAlignment::Center => 1,
                ParagraphAlignment::End => 2,
                ParagraphAlignment::Justify => 3,
            },
            direction,
            page_break,
            master,
        }
    }

    pub(super) fn is_inherited(&self) -> bool {
        self.alignment == 0 && self.direction == 0 && !self.page_break && self.master.is_none()
    }

    fn master_attribute(&self) -> String {
        self.master.map_or_else(String::new, |index| {
            format!(" style:master-page-name=\"{}\"", master_name(index))
        })
    }

    pub(super) fn parent(&self) -> &str {
        &self.parent
    }

    fn properties(&self) -> String {
        let mut output = String::new();
        match self.alignment {
            1 => output.push_str(" fo:text-align=\"center\""),
            2 => output.push_str(" fo:text-align=\"end\""),
            3 => output.push_str(" fo:text-align=\"justify\""),
            _ => {}
        }
        match self.direction {
            1 => output.push_str(" style:writing-mode=\"lr-tb\""),
            2 => output.push_str(" style:writing-mode=\"rl-tb\""),
            _ => {}
        }
        if self.page_break {
            output.push_str(" fo:break-before=\"page\"");
        }
        output
    }
}

pub(super) fn heading_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::Level1 => 1,
        HeadingLevel::Level2 => 2,
        HeadingLevel::Level3 => 3,
        HeadingLevel::Level4 => 4,
        HeadingLevel::Level5 => 5,
        HeadingLevel::Level6 => 6,
    }
}

pub(super) const MAX_LIST_STYLES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ListKey {
    pub(super) prefix: String,
    pub(super) format: &'static str,
    pub(super) suffix: String,
}

#[derive(Default)]
pub(super) struct Catalog {
    lists: BTreeMap<ListKey, String>,
    texts: BTreeMap<TextKey, String>,
    paragraphs: BTreeMap<ParagraphKey, String>,
    named: BTreeSet<String>,
}

impl Catalog {
    pub(super) fn text(&mut self, key: TextKey) -> String {
        let next = self.texts.len() + 1;
        self.texts
            .entry(key)
            .or_insert_with(|| format!("T{next}"))
            .clone()
    }

    pub(super) fn paragraph(&mut self, key: ParagraphKey) -> String {
        let next = self.paragraphs.len() + 1;
        self.paragraphs
            .entry(key)
            .or_insert_with(|| format!("P{next}"))
            .clone()
    }

    pub(super) fn list(&mut self, key: ListKey) -> Option<String> {
        if let Some(id) = self.lists.get(&key) {
            return Some(id.clone());
        }
        if self.lists.len() >= MAX_LIST_STYLES {
            return None;
        }
        let id = format!("IqlebList{}", self.lists.len() + 1);
        self.lists.insert(key, id.clone());
        Some(id)
    }

    pub(super) fn name(&mut self, name: &str) {
        self.named.insert(name.to_owned());
    }

    pub(super) fn automatic(&self) -> String {
        let mut output = String::new();
        for (key, id) in &self.texts {
            output.push_str(&format!(
                "<style:style style:name=\"{id}\" style:family=\"text\"><style:text-properties{}/></style:style>",
                key.properties()
            ));
        }
        for (key, id) in &self.paragraphs {
            output.push_str(&format!(
                "<style:style style:name=\"{id}\" style:family=\"paragraph\" style:parent-style-name=\"{}\"{}><style:paragraph-properties{}/></style:style>",
                key.parent(),
                key.master_attribute(),
                key.properties()
            ));
        }
        output.push_str(LIST_STYLES);
        for (key, id) in &self.lists {
            output.push_str(&numbered_list_style(id, key));
        }
        output.push_str(TABLE_STYLES);
        output.push_str(FRAME_STYLE);
        output
    }

    pub(super) fn named_styles(&self) -> String {
        let mut output = String::from(
            "<style:default-style style:family=\"paragraph\"><style:paragraph-properties fo:orphans=\"2\" fo:widows=\"2\"/></style:default-style>\
<style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\"><style:paragraph-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0.25cm\"/></style:style>",
        );
        const SIZES: [&str; 6] = ["16pt", "14pt", "13pt", "12pt", "11pt", "11pt"];
        for (index, size) in SIZES.iter().enumerate() {
            let level = index + 1;
            output.push_str(&format!(
                "<style:style style:name=\"Heading_20_{level}\" style:display-name=\"Heading {level}\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:default-outline-level=\"{level}\" style:class=\"text\"><style:paragraph-properties fo:margin-top=\"0.4cm\" fo:margin-bottom=\"0.2cm\" fo:keep-with-next=\"always\"/><style:text-properties fo:font-size=\"{size}\" fo:font-weight=\"bold\"/></style:style>"
            ));
        }
        for name in &self.named {
            if name.starts_with("Heading_20_") {
                continue;
            }
            let font = if name.starts_with("Iqleb code") {
                format!("<style:text-properties fo:font-family=\"{CODE_FONT}\"/>")
            } else {
                String::new()
            };
            output.push_str(&format!(
                "<style:style style:name=\"{}\" style:display-name=\"{}\" style:family=\"paragraph\" style:parent-style-name=\"Standard\">{font}</style:style>",
                style_id(name),
                escape(name)
            ));
        }
        output
    }
}

fn numbered_list_style(id: &str, key: &ListKey) -> String {
    let mut output = format!("<text:list-style style:name=\"{id}\">");
    for (level, position) in [(1, "1.27"), (2, "1.905"), (3, "2.54")] {
        output.push_str(&format!(
            "<text:list-level-style-number text:level=\"{level}\" style:num-prefix=\"{}\" style:num-suffix=\"{}\" style:num-format=\"{}\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" text:list-tab-stop-position=\"{position}cm\" fo:text-indent=\"-0.635cm\" fo:margin-left=\"{position}cm\"/></style:list-level-properties></text:list-level-style-number>",
            escape(&key.prefix),
            escape(&key.suffix),
            key.format
        ));
    }
    output.push_str("</text:list-style>");
    output
}

const LIST_STYLES: &str = "<text:list-style style:name=\"IqlebBullets\">\
<text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"\u{2022}\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" text:list-tab-stop-position=\"1.27cm\" fo:text-indent=\"-0.635cm\" fo:margin-left=\"1.27cm\"/></style:list-level-properties></text:list-level-style-bullet>\
<text:list-level-style-bullet text:level=\"2\" text:bullet-char=\"\u{25e6}\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" text:list-tab-stop-position=\"1.905cm\" fo:text-indent=\"-0.635cm\" fo:margin-left=\"1.905cm\"/></style:list-level-properties></text:list-level-style-bullet>\
<text:list-level-style-bullet text:level=\"3\" text:bullet-char=\"\u{25aa}\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" text:list-tab-stop-position=\"2.54cm\" fo:text-indent=\"-0.635cm\" fo:margin-left=\"2.54cm\"/></style:list-level-properties></text:list-level-style-bullet>\
</text:list-style>\
<text:list-style style:name=\"IqlebNumbers\">\
<text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"1\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" text:list-tab-stop-position=\"1.27cm\" fo:text-indent=\"-0.635cm\" fo:margin-left=\"1.27cm\"/></style:list-level-properties></text:list-level-style-number>\
<text:list-level-style-number text:level=\"2\" style:num-suffix=\".\" style:num-format=\"1\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" text:list-tab-stop-position=\"1.905cm\" fo:text-indent=\"-0.635cm\" fo:margin-left=\"1.905cm\"/></style:list-level-properties></text:list-level-style-number>\
<text:list-level-style-number text:level=\"3\" style:num-suffix=\".\" style:num-format=\"1\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" text:list-tab-stop-position=\"2.54cm\" fo:text-indent=\"-0.635cm\" fo:margin-left=\"2.54cm\"/></style:list-level-properties></text:list-level-style-number>\
</text:list-style>";

const TABLE_STYLES: &str = "<style:style style:name=\"IqlebTable\" style:family=\"table\"><style:table-properties style:width=\"17cm\" table:align=\"margins\"/></style:style>\
<style:style style:name=\"IqlebCell\" style:family=\"table-cell\"><style:table-cell-properties fo:padding=\"0.097cm\" fo:border=\"0.5pt solid #000000\"/></style:style>";

const FRAME_STYLE: &str = "<style:style style:name=\"IqlebFrame\" style:family=\"graphic\"><style:graphic-properties style:wrap=\"none\" style:vertical-pos=\"top\" style:vertical-rel=\"baseline\" style:horizontal-pos=\"center\" style:horizontal-rel=\"paragraph\"/></style:style>";
