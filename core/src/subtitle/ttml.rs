use std::collections::{HashMap, HashSet};

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::error::CaptionError;
use super::markup::push_text;
use super::model::{Captions, Construct, Cue, Span, Style};
use super::ttml_time::{Clock, DropMode, Smpte};
use crate::read::xml_records::{MAX_ATTRIBUTES, MAX_DEPTH, MAX_ELEMENTS, MAX_NAME_BYTES};

pub const TTML_NAMESPACES: [&str; 2] = [
    "http://www.w3.org/ns/ttml",
    "http://www.w3.org/2006/10/ttaf1",
];

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn steps(count: usize) {
    STEPS.with(|steps| steps.set(steps.get() + count));
}

const STYLES: [Style; 3] = [Style::Italic, Style::Bold, Style::Underline];

type Flags = [bool; 3];
type Choices = [Option<bool>; 3];

#[derive(Default, Clone)]
struct Look {
    choices: Choices,
    other: bool,
}

struct Frame {
    name: String,
    base: u64,
    end: Option<u64>,
    sequential: bool,
    closes: Option<u64>,
    latest: u64,
    flags: Flags,
    preserve: bool,
}

struct Paragraph {
    start: u64,
    end: u64,
    spans: Vec<Span>,
    open: Vec<usize>,
    verbatim: bool,
}

fn xml(detail: impl std::fmt::Display) -> CaptionError {
    CaptionError::Xml {
        detail: detail.to_string(),
    }
}

fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

pub(super) fn attributes(tag: &BytesStart<'_>) -> Result<Vec<(String, String)>, CaptionError> {
    let mut found = Vec::new();
    let mut iter = tag.attributes();
    iter.with_checks(true);
    for attribute in iter {
        let attribute = attribute.map_err(xml)?;
        if found.len() >= MAX_ATTRIBUTES {
            return Err(xml(format!(
                "an element has more than the limit of {MAX_ATTRIBUTES} attributes"
            )));
        }
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(xml)?
            .into_owned();
        found.push((attribute.key.into_inner().to_owned(), value));
    }
    Ok(found)
}

pub(super) fn element_name(tag: &BytesStart<'_>) -> Result<String, CaptionError> {
    let name = tag.name().into_inner();
    if name.len() > MAX_NAME_BYTES {
        return Err(xml(format!(
            "an element name is longer than the limit of {MAX_NAME_BYTES} bytes"
        )));
    }
    Ok(name.to_owned())
}

fn attribute<'a>(found: &'a [(String, String)], name: &str) -> Option<&'a str> {
    found
        .iter()
        .find(|(key, _)| local(key) == name)
        .map(|(_, value)| value.as_str())
}

fn is_timed(found: &[(String, String)]) -> bool {
    ["begin", "end", "dur"]
        .iter()
        .any(|name| attribute(found, name).is_some())
}

fn reference(entity: &BytesRef<'_>) -> Result<char, CaptionError> {
    if entity.is_char_ref() {
        return entity
            .resolve_char_ref()
            .map_err(xml)?
            .ok_or_else(|| xml("a character reference is not terminated"));
    }
    let name: &str = entity;
    resolve_predefined_entity(name)
        .and_then(|text| text.chars().next())
        .ok_or_else(|| {
            xml(format!(
                "the entity '&{name};' is not one of the five predefined entities; custom entities are refused"
            ))
        })
}

pub(super) fn declares_ttml(tag: &BytesStart<'_>) -> bool {
    let Ok(name) = element_name(tag) else {
        return false;
    };
    let prefix = name.rsplit_once(':').map(|(prefix, _)| prefix);
    let Ok(found) = attributes(tag) else {
        return false;
    };
    local(&name) == "tt"
        && found.iter().any(|(key, value)| {
            let declared = match (key.as_str(), prefix) {
                ("xmlns", None) => true,
                (key, Some(prefix)) => key.strip_prefix("xmlns:") == Some(prefix),
                _ => false,
            };
            declared && TTML_NAMESPACES.contains(&value.as_str())
        })
}

fn flag(look: &mut Look, name: &str, value: &str) {
    let has = |wanted: &str| value.split_whitespace().any(|part| part == wanted);
    let applies = match (name, value.trim()) {
        ("fontStyle", "italic" | "oblique") => Some((0, true)),
        ("fontStyle", "normal") => Some((0, false)),
        ("fontWeight", "bold") => Some((1, true)),
        ("fontWeight", "normal") => Some((1, false)),
        ("textDecoration", _) if has("underline") => Some((2, true)),
        ("textDecoration", _) if has("none") || has("noUnderline") => Some((2, false)),
        ("fontStyle" | "fontWeight" | "textDecoration", _) => None,
        _ => {
            look.other = true;
            None
        }
    };
    if let Some((at, on)) = applies {
        look.choices[at] = Some(on);
    }
}

fn own_look(found: &[(String, String)], styles: &HashMap<String, Look>) -> Look {
    let mut look = Look::default();
    for (key, value) in found {
        if let Some(name) = key.strip_prefix("tts:") {
            flag(&mut look, name, value);
        }
    }
    if let Some(ids) = attribute(found, "style") {
        for id in ids.split_whitespace().rev() {
            if let Some(referenced) = styles.get(id) {
                for (own, inherited) in look.choices.iter_mut().zip(referenced.choices) {
                    *own = own.or(inherited);
                }
                look.other |= referenced.other;
            }
        }
    }
    look
}

fn inherit(inherited: Flags, look: &Look) -> Flags {
    std::array::from_fn(|at| look.choices[at].unwrap_or(inherited[at]))
}

const DEFAULT_FRAME_RATE: f64 = 30.0;

fn base_rate(found: &[(String, String)]) -> Option<f64> {
    attribute(found, "frameRate")?.trim().parse().ok()
}

fn effective_rate(found: &[(String, String)], base: f64) -> Option<f64> {
    let multiplier = match attribute(found, "frameRateMultiplier") {
        Some(text) => {
            let mut parts = text.split_whitespace();
            let (numerator, denominator): (f64, f64) =
                (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
            numerator / denominator
        }
        None => 1.0,
    };
    let rate = base * multiplier;
    (rate.is_finite() && rate > 0.0).then_some(rate)
}

fn parse_smpte(found: &[(String, String)]) -> Result<Option<Smpte>, CaptionError> {
    if attribute(found, "timeBase").map(str::trim) != Some("smpte") {
        return Ok(None);
    }
    let drop_mode = match attribute(found, "dropMode").map(str::trim) {
        None | Some("nonDrop") => DropMode::None,
        Some("dropNTSC") => DropMode::Ntsc,
        Some("dropPAL") => DropMode::Pal,
        Some(other) => {
            return Err(xml(format!(
                "the dropMode '{}' is not nonDrop, dropNTSC or dropPAL",
                other.chars().take(40).collect::<String>()
            )))
        }
    };
    let labels_per_second = match attribute(found, "frameRate") {
        Some(_) => base_rate(found),
        None => Some(DEFAULT_FRAME_RATE),
    };
    labels_per_second
        .and_then(|labels_per_second| {
            Some(Smpte {
                labels_per_second,
                frame_rate: effective_rate(found, labels_per_second)?,
                drop_mode,
            })
        })
        .map(Some)
        .ok_or_else(|| xml("SMPTE time needs a usable frameRate and frameRateMultiplier"))
}

fn collapse(spans: &mut Vec<Span>, text: &str) {
    let mut out = String::new();
    let mut after_space = spans
        .iter()
        .rev()
        .find_map(|span| {
            #[cfg(test)]
            steps(1);
            match span {
                Span::Text(last) => Some(last.ends_with([' ', '\n'])),
                _ => None,
            }
        })
        .unwrap_or(true);
    for c in text.chars() {
        if matches!(c, ' ' | '\t' | '\r' | '\n') {
            if !after_space {
                out.push(' ');
            }
            after_space = true;
        } else {
            out.push(c);
            after_space = false;
        }
    }
    push_text(spans, &out);
}

fn trim_tail(spans: &mut Vec<Span>) {
    let found = spans.iter_mut().enumerate().rev().find_map(|(at, span)| {
        #[cfg(test)]
        steps(1);
        match span {
            Span::Text(last) => Some((at, last)),
            _ => None,
        }
    });
    if let Some((at, last)) = found {
        last.truncate(last.trim_end_matches(' ').len());
        if last.is_empty() {
            spans.remove(at);
        }
    }
}

impl Paragraph {
    fn switch(&mut self, wanted: Flags) {
        let kept = self
            .open
            .iter()
            .position(|at| !wanted[*at])
            .unwrap_or(self.open.len());
        for at in self.open.drain(kept..).rev() {
            if self.spans.last() == Some(&Span::Open(STYLES[at])) {
                self.spans.pop();
            } else {
                self.spans.push(Span::Close(STYLES[at]));
            }
        }
        for at in 0..STYLES.len() {
            if wanted[at] && !self.open.contains(&at) {
                self.open.push(at);
                self.spans.push(Span::Open(STYLES[at]));
            }
        }
    }
}

struct Reading {
    captions: Captions,
    clock: Clock,
    styles: HashMap<String, Look>,
    stack: Vec<Frame>,
    paragraph: Option<Paragraph>,
    skipping: usize,
    root_seen: bool,
    elements: u64,
    foreign: HashSet<String>,
    root_namespace: Option<String>,
}

impl Reading {
    fn is_foreign(&mut self, full: &str, found: &[(String, String)]) -> bool {
        for (name, value) in found {
            if let Some(prefix) = name.strip_prefix("xmlns:") {
                if self.is_ttml(value) {
                    self.foreign.remove(prefix);
                } else {
                    self.foreign.insert(prefix.to_owned());
                }
            }
        }
        match full.split_once(':') {
            Some((prefix, _)) => self.foreign.contains(prefix),
            None => attribute(found, "xmlns").is_some_and(|namespace| !self.is_ttml(namespace)),
        }
    }

    fn is_ttml(&self, namespace: &str) -> bool {
        TTML_NAMESPACES.contains(&namespace) || self.root_namespace.as_deref() == Some(namespace)
    }

    fn parent(&self) -> (u64, Option<u64>, Flags) {
        self.stack.last().map_or((0, None, [false; 3]), |frame| {
            (frame.base, frame.end, frame.flags)
        })
    }

    fn child_ended(&mut self, at: u64) {
        if let Some(frame) = self.stack.last_mut() {
            frame.latest = frame.latest.max(at);
            if frame.sequential {
                frame.base = at;
            }
        }
    }

    fn preserving(&self) -> bool {
        self.stack.last().is_some_and(|frame| frame.preserve)
    }

    fn preserves(&self, found: &[(String, String)]) -> bool {
        found
            .iter()
            .find(|(key, _)| key == "xml:space")
            .map_or_else(|| self.preserving(), |(_, value)| value == "preserve")
    }

    fn enter(&mut self, name: String, flags: Flags, preserve: bool) {
        let (base, end, _) = self.parent();
        self.stack.push(Frame {
            name,
            base,
            end,
            sequential: false,
            closes: None,
            latest: base,
            flags,
            preserve,
        });
    }

    fn start(&mut self, tag: &BytesStart<'_>, empty: bool) -> Result<(), CaptionError> {
        self.elements += 1;
        if self.elements > MAX_ELEMENTS {
            return Err(xml(format!(
                "it has more than the limit of {MAX_ELEMENTS} elements"
            )));
        }
        if self.stack.len() + 1 > MAX_DEPTH {
            return Err(xml(format!(
                "elements are nested deeper than the limit of {MAX_DEPTH}"
            )));
        }
        let full = element_name(tag)?;
        let name = local(&full).to_owned();
        if !self.root_seen {
            self.root_seen = true;
            if name != "tt" {
                return Err(CaptionError::NotTtml);
            }
        }
        let found = attributes(tag)?;
        if self.stack.is_empty() {
            let declaration = full.split_once(':').map_or_else(
                || "xmlns".to_owned(),
                |(prefix, _)| format!("xmlns:{prefix}"),
            );
            self.root_namespace = found
                .iter()
                .find(|(key, _)| *key == declaration)
                .map(|(_, value)| value.clone());
            self.clock = Clock {
                frame_rate: base_rate(&found).and_then(|base| effective_rate(&found, base)),
                smpte: parse_smpte(&found)?,
                tick_rate: attribute(&found, "tickRate")
                    .and_then(|text| text.trim().parse().ok())
                    .filter(|rate: &f64| rate.is_finite() && *rate > 0.0),
            };
        }
        if self.skipping > 0 {
            self.skipping += usize::from(!empty);
            return Ok(());
        }
        if self.is_foreign(&full, &found) && self.paragraph.is_some() {
            self.captions.count(Construct::Metadata);
            self.skipping += usize::from(!empty);
            return Ok(());
        }
        match name.as_str() {
            "metadata" => {
                self.captions.count(Construct::Metadata);
                self.skipping += usize::from(!empty);
                return Ok(());
            }
            "region" if self.in_head() => self.captions.count(Construct::Region),
            "style" if self.in_head() => {
                if let Some(id) = attribute(&found, "id") {
                    let look = own_look(&found, &self.styles);
                    self.styles.insert(id.to_owned(), look);
                }
            }
            "p" if !self.in_head() => return self.paragraph_start(&found, empty),
            "br" if self.paragraph.is_some() => {
                if let Some(paragraph) = self.paragraph.as_mut() {
                    if !paragraph.verbatim {
                        trim_tail(&mut paragraph.spans);
                    }
                    push_text(&mut paragraph.spans, "\n");
                }
            }
            "span" if self.paragraph.is_some() => {
                let look = own_look(&found, &self.styles);
                if look.other {
                    self.captions.count(Construct::Styling);
                }
                if attribute(&found, "region").is_some() {
                    self.captions.count(Construct::Region);
                }
                if is_timed(&found) {
                    self.captions.count(Construct::TimestampTag);
                }
                if !empty {
                    let flags = inherit(self.parent().2, &look);
                    if let Some(paragraph) = self.paragraph.as_mut() {
                        paragraph.switch(flags);
                    }
                    self.enter(name, flags, self.preserves(&found));
                }
                return Ok(());
            }
            "body" | "div" => {
                let (base, end, inherited) = self.parent();
                let (start, finish) = self.window(&found, base, end)?;
                let base = start.unwrap_or(base);
                let closes = ["end", "dur"]
                    .iter()
                    .any(|name| attribute(&found, name).is_some())
                    .then_some(finish)
                    .flatten();
                if empty {
                    self.child_ended(closes.unwrap_or(base));
                    return Ok(());
                }
                self.stack.push(Frame {
                    name,
                    base,
                    end: finish,
                    sequential: attribute(&found, "timeContainer") == Some("seq"),
                    closes,
                    latest: base,
                    flags: inherit(inherited, &own_look(&found, &self.styles)),
                    preserve: self.preserves(&found),
                });
                return Ok(());
            }
            _ => {}
        }
        if !empty {
            self.enter(name, self.parent().2, self.preserves(&found));
        }
        Ok(())
    }

    fn in_head(&self) -> bool {
        self.stack.iter().any(|frame| frame.name == "head")
    }

    fn window(
        &self,
        found: &[(String, String)],
        base: u64,
        parent_end: Option<u64>,
    ) -> Result<(Option<u64>, Option<u64>), CaptionError> {
        let time = |name: &str| {
            attribute(found, name)
                .map(|text| self.clock.parse(text))
                .transpose()
        };
        let begin = time("begin")?.map(|at| base.saturating_add(at));
        let end = time("end")?.map(|at| base.saturating_add(at));
        let span = time("dur")?.map(|dur| begin.unwrap_or(base).saturating_add(dur));
        let end = [end, span, parent_end].into_iter().flatten().min();
        Ok((begin, end))
    }

    fn paragraph_start(
        &mut self,
        found: &[(String, String)],
        empty: bool,
    ) -> Result<(), CaptionError> {
        let (base, parent_end, inherited) = self.parent();
        if !is_timed(found) {
            self.captions.count(Construct::UntimedBlock);
            self.skipping += usize::from(!empty);
            return Ok(());
        }
        let (begin, end) = self.window(found, base, parent_end)?;
        let start = begin.unwrap_or(base);
        let look = own_look(found, &self.styles);
        if look.other {
            self.captions.count(Construct::Styling);
        }
        if attribute(found, "region").is_some() {
            self.captions.count(Construct::Region);
        }
        let flags = inherit(inherited, &look);
        let end = match parent_end {
            Some(limit) if start >= limit => start,
            _ => end.unwrap_or(start),
        };
        let mut paragraph = Paragraph {
            start,
            end,
            spans: Vec::new(),
            open: Vec::new(),
            verbatim: false,
        };
        self.child_ended(end);
        paragraph.switch(flags);
        if empty {
            self.finish(paragraph)?;
        } else {
            let preserve = self.preserves(found);
            self.paragraph = Some(paragraph);
            self.enter("p".to_owned(), flags, preserve);
        }
        Ok(())
    }

    fn finish(&mut self, mut paragraph: Paragraph) -> Result<(), CaptionError> {
        paragraph.switch([false; 3]);
        if !paragraph.verbatim {
            trim_tail(&mut paragraph.spans);
        }
        for span in &paragraph.spans {
            if let Span::Open(style) = span {
                self.captions.count(style.construct());
            }
        }
        self.captions.push(Cue {
            start: paragraph.start,
            end: paragraph.end,
            spans: paragraph.spans,
        })
    }

    fn end(&mut self) -> Result<(), CaptionError> {
        if self.skipping > 0 {
            self.skipping -= 1;
            return Ok(());
        }
        let Some(frame) = self.stack.pop() else {
            return Ok(());
        };
        match frame.name.as_str() {
            "p" => {
                if let Some(paragraph) = self.paragraph.take() {
                    self.finish(paragraph)?;
                }
            }
            "span" => {
                let flags = self.parent().2;
                if let Some(paragraph) = self.paragraph.as_mut() {
                    paragraph.switch(flags);
                }
            }
            "body" | "div" => self.child_ended(frame.closes.unwrap_or(frame.latest)),
            _ => {}
        }
        Ok(())
    }

    fn text(&mut self, text: &str) {
        if self.skipping == 0 {
            let verbatim = self.preserving() && !text.contains('\n');
            if let Some(paragraph) = self.paragraph.as_mut() {
                paragraph.verbatim = verbatim;
                if verbatim {
                    push_text(&mut paragraph.spans, text);
                } else {
                    collapse(&mut paragraph.spans, text);
                }
            }
        }
    }
}

pub fn parse_ttml(text: &str) -> Result<Captions, CaptionError> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_end_names = true;
    reader.config_mut().expand_empty_elements = false;
    let mut reading = Reading {
        captions: Captions::default(),
        clock: Clock::default(),
        styles: HashMap::new(),
        stack: Vec::new(),
        paragraph: None,
        skipping: 0,
        root_seen: false,
        elements: 0,
        foreign: HashSet::new(),
        root_namespace: None,
    };
    loop {
        match reader.read_event().map_err(xml)? {
            Event::Eof => break,
            Event::DocType(_) => {
                return Err(xml(
                    "it declares a DOCTYPE; DTDs and entity declarations are refused, so no entity is expanded and nothing is fetched",
                ));
            }
            Event::Start(tag) => reading.start(&tag, false)?,
            Event::Empty(tag) => reading.start(&tag, true)?,
            Event::End(_) => reading.end()?,
            Event::Text(text) => reading.text(&text.xml10_content()),
            Event::CData(data) => reading.text(&data.xml10_content()),
            Event::GeneralRef(entity) => {
                let c = reference(&entity)?;
                reading.text(&c.to_string());
            }
            Event::Decl(_) | Event::Comment(_) | Event::PI(_) => {}
        }
    }
    if !reading.root_seen {
        return Err(CaptionError::NotTtml);
    }
    if !reading.stack.is_empty() {
        return Err(xml(
            "the file ends early, before </tt>; download or copy it again",
        ));
    }
    Ok(reading.captions)
}

pub fn looks_like_ttml(text: &str) -> bool {
    let mut reader = Reader::from_str(text);
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => return declares_ttml(&tag),
            Ok(
                Event::Decl(_)
                | Event::DocType(_)
                | Event::Comment(_)
                | Event::PI(_)
                | Event::Text(_),
            ) => {}
            _ => return false,
        }
    }
}

#[cfg(test)]
mod steps_tests;
