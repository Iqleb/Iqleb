use std::collections::BTreeMap;

use quick_xml::events::Event;
use quick_xml::reader::NsReader;

use crate::document_security::{SafetyError, WorkControl};

use super::super::{ParagraphAlignment, RgbColor, TextDirection};
use super::xml::{attributes, key, xml_error, Attributes};

const MAX_PARENT_DEPTH: usize = 24;
const MAX_STYLES: usize = 100_000;
const MAX_AFFIX_CHARS: usize = 64;
pub(super) const MAX_MASTER_PAGES: usize = super::super::odt_write::MAX_ODT_MASTER_PAGES;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TextProps {
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) underline: Option<bool>,
    pub(super) strike: Option<bool>,
    pub(super) shifted: Option<bool>,
    pub(super) color: Option<RgbColor>,
    pub(super) font: Option<String>,
    pub(super) size_half_points: Option<u16>,
}

impl TextProps {
    pub(super) fn over(&self, base: &Self) -> Self {
        Self {
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            underline: self.underline.or(base.underline),
            strike: self.strike.or(base.strike),
            shifted: self.shifted.or(base.shifted),
            color: self.color.or(base.color),
            font: self.font.clone().or_else(|| base.font.clone()),
            size_half_points: self.size_half_points.or(base.size_half_points),
        }
    }

    fn read(values: &Attributes) -> Self {
        let weight = values.get("fo:font-weight").map(|value| {
            value == "bold" || value.parse::<u32>().is_ok_and(|numeric| numeric >= 600)
        });
        let italic = values
            .get("fo:font-style")
            .map(|value| value == "italic" || value == "oblique");
        let line = |name: &str| values.get(name).map(|value| value != "none");
        let shifted = values
            .get("style:text-position")
            .map(|value| !value.starts_with("0%") && value != "0");
        let font = values
            .get("fo:font-family")
            .or_else(|| values.get("style:font-name"))
            .map(|value| value.trim().trim_matches(['\'', '"']).to_owned())
            .filter(|value| !value.is_empty());
        let size = values
            .get("fo:font-size")
            .and_then(|value| value.strip_suffix("pt"))
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|points| *points >= 0.5 && *points <= 1_000.0)
            .map(|points| (points * 2.0).round() as u16);
        Self {
            bold: weight,
            italic,
            underline: line("style:text-underline-style"),
            strike: line("style:text-line-through-style"),
            shifted,
            color: values.get("fo:color").and_then(|value| color(value)),
            font,
            size_half_points: size,
        }
    }
}

fn color(value: &str) -> Option<RgbColor> {
    let digits = value.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |range: std::ops::Range<usize>| u8::from_str_radix(&digits[range], 16).ok();
    Some(RgbColor {
        red: channel(0..2)?,
        green: channel(2..4)?,
        blue: channel(4..6)?,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ParagraphProps {
    pub(super) alignment: Option<ParagraphAlignment>,
    pub(super) direction: Option<TextDirection>,
    pub(super) page_break: Option<bool>,
}

impl ParagraphProps {
    fn over(self, base: Self) -> Self {
        Self {
            alignment: self.alignment.or(base.alignment),
            direction: self.direction.or(base.direction),
            page_break: self.page_break.or(base.page_break),
        }
    }

    fn read(values: &Attributes) -> Self {
        let alignment = values
            .get("fo:text-align")
            .and_then(|value| match value.as_str() {
                "start" | "left" => Some(ParagraphAlignment::Start),
                "end" | "right" => Some(ParagraphAlignment::End),
                "center" => Some(ParagraphAlignment::Center),
                "justify" => Some(ParagraphAlignment::Justify),
                _ => None,
            });
        let direction = values
            .get("style:writing-mode")
            .and_then(|value| match value.as_str() {
                "rl-tb" | "rl" => Some(TextDirection::RightToLeft),
                "lr-tb" | "lr" => Some(TextDirection::LeftToRight),
                _ => None,
            });
        let page_break = values.get("fo:break-before").map(|value| value == "page");
        Self {
            alignment,
            direction,
            page_break,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct StyleDef {
    parent: Option<String>,
    display_name: Option<String>,
    automatic: bool,
    outline: Option<usize>,
    list_style: Option<String>,
    master: Option<String>,
    text: TextProps,
    paragraph: ParagraphProps,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ListLevel {
    pub(super) numbered: bool,
    pub(super) format: String,
    pub(super) prefix: String,
    pub(super) suffix: String,
    pub(super) start: u32,
    pub(super) bullet: String,
    pub(super) display: usize,
}

impl ListLevel {
    fn read(values: &Attributes, numbered: bool) -> Self {
        let text = |name: &str| {
            let value = values.get(name)?;
            Some(value.chars().take(MAX_AFFIX_CHARS).collect::<String>())
        };
        let number = |name: &str| values.get(name).and_then(|value| value.parse::<u32>().ok());
        Self {
            numbered,
            format: text("style:num-format").unwrap_or_default(),
            prefix: text("style:num-prefix").unwrap_or_default(),
            suffix: text("style:num-suffix").unwrap_or_default(),
            start: number("text:start-value").unwrap_or(1),
            bullet: text("text:bullet-char").unwrap_or_else(|| "\u{2022}".to_owned()),
            display: number("text:display-levels").unwrap_or(1) as usize,
        }
    }
}

fn list_level(values: &Attributes) -> usize {
    values
        .get("text:level")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 10)
}

#[derive(Default)]
pub(super) struct Styles {
    by_name: BTreeMap<(String, String), StyleDef>,
    pub(super) lists: BTreeMap<String, BTreeMap<usize, ListLevel>>,
    pub(super) outline: BTreeMap<usize, ListLevel>,
    masters: Vec<String>,
    pub(super) skipped_masters: u64,
}

pub(super) struct Resolved {
    pub(super) text: TextProps,
    pub(super) paragraph: ParagraphProps,
    pub(super) name: Option<String>,
    pub(super) outline: Option<usize>,
    pub(super) chapter: Option<usize>,
    pub(super) list_style: Option<String>,
    pub(super) master: Option<String>,
}

impl Styles {
    pub(super) fn read(
        &mut self,
        xml: &[u8],
        automatic_default: bool,
        stop_at_body: bool,
        control: &WorkControl,
    ) -> Result<(), SafetyError> {
        let mut reader = NsReader::from_reader(xml);
        let mut buffer = Vec::new();
        let mut current: Option<((String, String), StyleDef)> = None;
        let mut list: Option<(String, BTreeMap<usize, ListLevel>)> = None;
        let mut automatic = automatic_default;
        loop {
            control.checkpoint()?;
            let (namespace, event) = reader
                .read_resolved_event_into(&mut buffer)
                .map_err(xml_error)?;
            let empty = matches!(event, Event::Empty(_));
            match &event {
                Event::Start(element) | Event::Empty(element) => {
                    let name = key(&namespace, element.local_name());
                    let values = attributes(&reader, element)?;
                    match name.as_str() {
                        "office:body" if stop_at_body => return Ok(()),
                        "office:styles" => automatic = false,
                        "office:automatic-styles" => automatic = true,
                        "style:master-page" => {
                            if let Some(master) = values.get("style:name") {
                                if !self.masters.contains(master) {
                                    if self.masters.len() < MAX_MASTER_PAGES {
                                        self.masters.push(master.clone());
                                    } else {
                                        self.skipped_masters += 1;
                                    }
                                }
                            }
                        }
                        "style:style" => {
                            if self.by_name.len() >= MAX_STYLES {
                                return Ok(());
                            }
                            let family = values.get("style:family").cloned().unwrap_or_default();
                            if let Some(style_name) = values.get("style:name") {
                                let definition = StyleDef {
                                    parent: values.get("style:parent-style-name").cloned(),
                                    display_name: values.get("style:display-name").cloned(),
                                    automatic,
                                    outline: values
                                        .get("style:default-outline-level")
                                        .and_then(|value| value.parse::<usize>().ok()),
                                    list_style: values.get("style:list-style-name").cloned(),
                                    master: values
                                        .get("style:master-page-name")
                                        .filter(|value| !value.is_empty())
                                        .cloned(),
                                    ..StyleDef::default()
                                };
                                let entry = ((family, style_name.clone()), definition);
                                if empty {
                                    self.by_name.insert(entry.0, entry.1);
                                } else {
                                    current = Some(entry);
                                }
                            }
                        }
                        "style:text-properties" => {
                            if let Some((_, definition)) = current.as_mut() {
                                definition.text = TextProps::read(&values);
                            }
                        }
                        "style:paragraph-properties" => {
                            if let Some((_, definition)) = current.as_mut() {
                                definition.paragraph = ParagraphProps::read(&values);
                            }
                        }
                        "text:list-style" => {
                            if let Some(style_name) = values.get("style:name") {
                                if empty {
                                    self.lists.insert(style_name.clone(), BTreeMap::new());
                                } else {
                                    list = Some((style_name.clone(), BTreeMap::new()));
                                }
                            }
                        }
                        "text:outline-level-style" => {
                            self.outline
                                .insert(list_level(&values), ListLevel::read(&values, true));
                        }
                        "text:list-level-style-number" | "text:list-level-style-bullet" => {
                            if let Some((_, levels)) = list.as_mut() {
                                let level = list_level(&values);
                                levels.insert(
                                    level,
                                    ListLevel::read(
                                        &values,
                                        name == "text:list-level-style-number",
                                    ),
                                );
                            }
                        }
                        _ => {}
                    }
                }
                Event::End(element) => {
                    let name = key(&namespace, element.local_name());
                    match name.as_str() {
                        "style:style" => {
                            if let Some((identity, definition)) = current.take() {
                                self.by_name.insert(identity, definition);
                            }
                        }
                        "text:list-style" => {
                            if let Some((style_name, levels)) = list.take() {
                                self.lists.insert(style_name, levels);
                            }
                        }
                        _ => {}
                    }
                }
                Event::Eof => return Ok(()),
                _ => {}
            }
            buffer.clear();
        }
    }

    pub(super) fn first_master(&self) -> Option<&String> {
        self.masters.first()
    }

    pub(super) fn has_master(&self, name: &str) -> bool {
        self.masters.iter().any(|master| master == name)
    }

    pub(super) fn list_level(&self, style: &str, level: usize) -> Option<&ListLevel> {
        self.lists.get(style)?.get(&(level + 1).min(10))
    }

    pub(super) fn resolve(&self, family: &str, name: &str) -> Resolved {
        let mut text = TextProps::default();
        let mut paragraph = ParagraphProps::default();
        let mut display = None;
        let mut outline = None;
        let mut chapter = None;
        let mut list_style = None;
        let mut master = None;
        let mut current = Some(name.to_owned());
        for _ in 0..MAX_PARENT_DEPTH {
            let Some(style_name) = current.take() else {
                break;
            };
            let Some(definition) = self.by_name.get(&(family.to_owned(), style_name.clone()))
            else {
                break;
            };
            if outline.is_none() {
                outline = definition.outline.or_else(|| {
                    style_name
                        .strip_prefix("Heading_20_")
                        .and_then(|level| level.parse::<usize>().ok())
                });
            }
            if list_style.is_none() {
                list_style.clone_from(&definition.list_style);
            }
            if master.is_none() {
                master.clone_from(&definition.master);
            }
            text = text.over(&definition.text);
            paragraph = paragraph.over(definition.paragraph);
            if display.is_none() && !definition.automatic {
                chapter = definition.outline.filter(|level| *level > 0);
                display = Some(
                    definition
                        .display_name
                        .clone()
                        .unwrap_or_else(|| style_name.clone()),
                );
            }
            current.clone_from(&definition.parent);
        }
        Resolved {
            text,
            paragraph,
            name: display,
            outline,
            chapter,
            list_style,
            master,
        }
    }
}
