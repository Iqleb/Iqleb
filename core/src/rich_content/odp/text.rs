use std::collections::BTreeMap;
use std::mem::size_of;
use std::rc::Rc;

use super::super::{
    Bullet, Link, ListItem, Paragraph, ParagraphAlignment, ParagraphSpacing, ParagraphStyle, Run,
    RunDetail, SlideParagraph, TabStop, TextDirection, TextStyle,
};
use super::reader::Reader;
use super::styles::{FontSize, ListStyle, Marker, StyleProps};
use super::tree::{Child, Node};
use crate::document_security::{is_inert_hyperlink_target, SafetyError};

const MAX_REPEATED_SPACES: usize = 1_000;
const MAX_LIST_LEVEL: u8 = 8;
const SKIPPED: [&str; 7] = [
    "office:annotation",
    "text:note",
    "text:bookmark",
    "text:bookmark-start",
    "text:bookmark-end",
    "text:soft-page-break",
    "text:index-title-template",
];

type Counters = Vec<(u8, String, u32, u32)>;

#[derive(Default)]
pub(super) struct Numbering {
    counters: Counters,
    last: Counters,
    named: BTreeMap<String, Counters>,
    restart: Option<(u8, u32)>,
}

impl Numbering {
    fn resume(&mut self, list: &Node) {
        let continued = match list.attr("text:continue-list") {
            Some(id) => self.named.get(id),
            None => (list.attr("text:continue-numbering") == Some("true")).then_some(&self.last),
        };
        if let Some(continued) = continued {
            self.counters.clone_from(continued);
            for (_, _, number, start) in &mut self.counters {
                *start = number.saturating_add(1);
            }
        }
    }

    fn end(&mut self, list: &Node) {
        self.last.clone_from(&self.counters);
        if let Some(id) = list.attr("xml:id") {
            self.named.insert(id.to_owned(), self.counters.clone());
        }
    }

    fn item(&mut self, level: u8, bullet: &mut Bullet) -> Option<ListItem> {
        self.counters.retain(|(counted, ..)| *counted <= level);
        let previous = self
            .counters
            .iter()
            .position(|(counted, ..)| *counted == level)
            .map(|index| self.counters.remove(index));
        match bullet {
            Bullet::None => None,
            Bullet::Character(marker) => Some(ListItem {
                level,
                number: None,
                marker: marker.clone(),
            }),
            Bullet::AutoNumber { scheme, start_at } => {
                let restart = self.restart.take_if(|(at, _)| *at == level);
                let previous = previous.filter(|_| restart.is_none());
                let start_at_item = restart.map_or(*start_at, |(_, value)| value);
                let (number, start) = match previous {
                    Some((_, counted, number, start)) if &counted == scheme => {
                        (number.saturating_add(1), start)
                    }
                    _ => (start_at_item, start_at_item),
                };
                *start_at = start;
                self.counters.push((level, scheme.clone(), number, start));
                Some(ListItem {
                    level,
                    number: Some(number),
                    marker: number_marker(scheme, number),
                })
            }
        }
    }
}

struct Inline {
    runs: Vec<Run>,
    details: Vec<RunDetail>,
    after_space: bool,
}

fn scheme(format: &str, prefix: &str, suffix: &str) -> String {
    let body = match format {
        "a" => "alphaLc",
        "A" => "alphaUc",
        "i" => "romanLc",
        "I" => "romanUc",
        _ => "arabic",
    };
    let ending = match (prefix, suffix) {
        ("(", ")") => "ParenBoth",
        (_, ")") => "ParenR",
        (_, ".") => "Period",
        _ => "Plain",
    };
    format!("{body}{ending}")
}

fn number_marker(scheme: &str, number: u32) -> String {
    let (body, ending) = ["Period", "ParenR", "ParenBoth", "Plain"]
        .iter()
        .find_map(|ending| scheme.strip_suffix(ending).map(|body| (body, *ending)))
        .unwrap_or((scheme, "Period"));
    let value = match body {
        "alphaLc" => letters(number, b'a'),
        "alphaUc" => letters(number, b'A'),
        "romanLc" => roman(number).to_ascii_lowercase(),
        "romanUc" => roman(number),
        _ => number.to_string(),
    };
    match ending {
        "ParenBoth" => format!("({value})"),
        "ParenR" => format!("{value})"),
        "Plain" => value,
        _ => format!("{value}."),
    }
}

fn letters(number: u32, first: u8) -> String {
    let mut remaining = number;
    let mut output = Vec::new();
    while remaining > 0 {
        remaining -= 1;
        output.push(first + (remaining % 26) as u8);
        remaining /= 26;
    }
    output.reverse();
    String::from_utf8_lossy(&output).into_owned()
}

fn roman(number: u32) -> String {
    if number == 0 || number > 3_999 {
        return number.to_string();
    }
    let mut remaining = number;
    let mut output = String::new();
    for (value, text) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while remaining >= value {
            output.push_str(text);
            remaining -= value;
        }
    }
    output
}

impl Reader<'_> {
    pub(super) fn paragraphs(
        &mut self,
        container: &Node,
        props: &StyleProps,
    ) -> Result<Vec<SlideParagraph>, SafetyError> {
        let mut output = Vec::new();
        let mut numbering = Numbering::default();
        self.collect(
            container,
            props,
            None,
            (0, true),
            &mut numbering,
            &mut output,
        )?;
        Ok(output)
    }

    fn collect(
        &mut self,
        node: &Node,
        props: &StyleProps,
        list: Option<&Rc<ListStyle>>,
        (depth, marked): (u8, bool),
        numbering: &mut Numbering,
        output: &mut Vec<SlideParagraph>,
    ) -> Result<(), SafetyError> {
        for child in node.elements() {
            self.control.checkpoint()?;
            match child.name.as_str() {
                "text:p" | "text:h" => {
                    output.push(self.paragraph(child, props, list, depth, marked, numbering)?);
                }
                "text:list" => {
                    let style = child
                        .attr("text:style-name")
                        .and_then(|name| self.styles.lists.get(name).cloned())
                        .or_else(|| list.cloned());
                    if depth == 0 {
                        numbering.resume(child);
                    }
                    for item in child.elements() {
                        numbering.restart = item
                            .attr("text:start-value")
                            .and_then(|value| value.parse().ok())
                            .map(|value| (depth.min(MAX_LIST_LEVEL), value));
                        self.collect(
                            item,
                            props,
                            style.as_ref(),
                            (depth.saturating_add(1), item.name != "text:list-header"),
                            numbering,
                            output,
                        )?;
                    }
                    if depth == 0 {
                        numbering.end(child);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn paragraph(
        &mut self,
        node: &Node,
        base: &StyleProps,
        list: Option<&Rc<ListStyle>>,
        depth: u8,
        marked: bool,
        numbering: &mut Numbering,
    ) -> Result<SlideParagraph, SafetyError> {
        let mut props = base.clone();
        props.merge(
            &self
                .styles
                .resolve("paragraph", node.attr("text:style-name")),
        );
        let level = depth.saturating_sub(1).min(MAX_LIST_LEVEL);
        let mut bullet = if depth == 0 || !marked {
            Bullet::None
        } else {
            let entry = list.and_then(|list| {
                list.get(&depth.min(10))
                    .or_else(|| list.values().next_back())
            });
            match entry {
                Some(entry) => {
                    if entry.margin_left.is_some() {
                        props.margin_left = entry.margin_left;
                        props.indent = entry.indent;
                    }
                    match &entry.marker {
                        Marker::Bullet(character) if character.is_empty() => Bullet::None,
                        Marker::Bullet(character) => Bullet::Character(character.clone()),
                        Marker::Number {
                            format,
                            prefix,
                            suffix,
                            start,
                        } => Bullet::AutoNumber {
                            scheme: scheme(format, prefix, suffix),
                            start_at: *start,
                        },
                    }
                }
                None => Bullet::Character("•".to_owned()),
            }
        };
        let mut inline = Inline {
            runs: Vec::new(),
            details: Vec::new(),
            after_space: true,
        };
        let marker_bytes = match &bullet {
            Bullet::Character(marker) => 2 * marker.len(),
            _ => 0,
        };
        let tab_bytes = props.tabs.as_ref().map_or(0, Vec::len) * size_of::<TabStop>();
        self.hold(size_of::<SlideParagraph>() + marker_bytes + tab_bytes)?;
        self.inline(node, &props, None, &mut inline)?;
        let right_to_left = props.right_to_left.unwrap_or(false);
        let alignment = match props.align.as_deref() {
            Some("center") => ParagraphAlignment::Center,
            Some("justify") => ParagraphAlignment::Justify,
            Some("end") => ParagraphAlignment::End,
            Some("right") if !right_to_left => ParagraphAlignment::End,
            Some("left") if right_to_left => ParagraphAlignment::End,
            _ => ParagraphAlignment::Start,
        };
        let list_item = if marked {
            numbering.item(level, &mut bullet)
        } else {
            None
        };
        Ok(SlideParagraph {
            paragraph: Paragraph {
                style: ParagraphStyle {
                    name: None,
                    heading: None,
                    alignment,
                    direction: if right_to_left {
                        TextDirection::RightToLeft
                    } else {
                        TextDirection::LeftToRight
                    },
                },
                runs: inline.runs,
                list: list_item,
                continues_item: None,
            },
            level,
            margin_left_emu: props.margin_left,
            indent_emu: props.indent,
            bullet,
            spacing: ParagraphSpacing {
                before: props.before,
                after: props.after,
                line: props.line,
            },
            run_details: inline.details,
            tab_stops: props.tabs.unwrap_or_default(),
        })
    }

    fn inline(
        &mut self,
        node: &Node,
        props: &StyleProps,
        link: Option<&Link>,
        inline: &mut Inline,
    ) -> Result<(), SafetyError> {
        for child in &node.children {
            match child {
                Child::Text(text) => {
                    let mut collapsed = String::new();
                    for character in text.chars() {
                        if matches!(character, ' ' | '\t' | '\n' | '\r') {
                            if !inline.after_space {
                                collapsed.push(' ');
                            }
                            inline.after_space = true;
                        } else {
                            collapsed.push(character);
                            inline.after_space = false;
                        }
                    }
                    self.push_run(inline, collapsed, props, link)?;
                }
                Child::Element(element) => {
                    self.control.checkpoint()?;
                    self.inline_element(element, props, link, inline)?;
                }
            }
        }
        Ok(())
    }

    fn inline_element(
        &mut self,
        element: &Node,
        props: &StyleProps,
        link: Option<&Link>,
        inline: &mut Inline,
    ) -> Result<(), SafetyError> {
        let (text, after_space) = match element.name.as_str() {
            "text:s" => {
                let count = element
                    .attr("text:c")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(1);
                (" ".repeat(count.min(MAX_REPEATED_SPACES)), false)
            }
            "text:tab" => ("\t".to_owned(), false),
            "text:line-break" => ("\n".to_owned(), true),
            "text:page-number" => (self.slide.to_string(), false),
            "presentation:header" => (self.header.as_deref().unwrap_or_default().to_owned(), false),
            "presentation:footer" => (self.footer.as_deref().unwrap_or_default().to_owned(), false),
            "presentation:date-time" => (
                self.date_time.as_deref().unwrap_or_default().to_owned(),
                false,
            ),
            name if SKIPPED.contains(&name) => return Ok(()),
            "text:a" => {
                let mut styled = props.clone();
                styled.merge(&self.styles.resolve("text", element.attr("text:style-name")));
                let target = element
                    .attr("xlink:href")
                    .filter(|target| is_inert_hyperlink_target(target))
                    .map(|target| Link {
                        target: target.to_owned(),
                        title: None,
                    });
                return self.inline(element, &styled, target.as_ref(), inline);
            }
            "text:span" => {
                let mut styled = props.clone();
                styled.merge(&self.styles.resolve("text", element.attr("text:style-name")));
                return self.inline(element, &styled, link, inline);
            }
            _ => return self.inline(element, props, link, inline),
        };
        self.push_run(inline, text, props, link)?;
        inline.after_space = after_space;
        Ok(())
    }

    fn push_run(
        &mut self,
        inline: &mut Inline,
        text: String,
        props: &StyleProps,
        link: Option<&Link>,
    ) -> Result<(), SafetyError> {
        if text.is_empty() {
            return Ok(());
        }
        let named: usize = [
            &props.font,
            &props.asian_font,
            &props.complex_font,
            &props.language,
        ]
        .into_iter()
        .flatten()
        .map(|value| value.len())
        .sum();
        let target = link.map_or(0, |link| link.target.len());
        self.hold(size_of::<Run>() + size_of::<RunDetail>() + text.len() + named + target)?;
        let owned = |value: &Option<Rc<str>>| value.as_deref().map(ToOwned::to_owned);
        let half_points = match props.size {
            Some(FontSize::Points(points)) => {
                Some((points * 2.0).round().clamp(1.0, 4000.0) as u16)
            }
            _ => None,
        };
        inline.runs.push(Run {
            text,
            style: TextStyle {
                name: None,
                bold: props.bold.unwrap_or(false),
                italic: props.italic.unwrap_or(false),
                underline: props.underline.unwrap_or(false),
                strikethrough: props.strikethrough.unwrap_or(false),
                font_family: owned(&props.font),
                font_size_half_points: half_points,
                color: props.color,
                direction: None,
            },
            link: link.cloned(),
            image: None,
        });
        inline.details.push(RunDetail {
            language: owned(&props.language),
            east_asian_font: owned(&props.asian_font),
            complex_script_font: owned(&props.complex_font),
            baseline_thousandths: props.baseline.unwrap_or(0),
        });
        Ok(())
    }
}
