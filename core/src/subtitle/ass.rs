use super::ass_text::{parse_ass_text, write_ass_text};
use super::error::CaptionError;
use super::markup::nonempty_lines;
use super::model::{Captions, Comment, Construct, Cue, Span};
use super::srt::normalized_lines;
use super::timestamp;

pub const MAX_SECTIONS: usize = 64;
pub const MAX_STYLES: usize = 4096;
pub const MAX_FORMAT_FIELDS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssVariant {
    Ass,
    Ssa,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Outside,
    Info,
    Styles,
    Events,
    Other,
}

struct EventFormat {
    fields: usize,
    start: usize,
    end: usize,
    style: Option<usize>,
    layer: Option<usize>,
    effect: Option<usize>,
}

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let head = line.get(..name.len())?;
    head.eq_ignore_ascii_case(name)
        .then(|| line[name.len()..].trim_start())
}

fn event_format(rest: &str, line: usize) -> Result<EventFormat, CaptionError> {
    let bad = |problem| CaptionError::BadFormat { line, problem };
    let names: Vec<String> = rest
        .split(',')
        .map(|name| name.trim().to_ascii_lowercase())
        .collect();
    if names.len() > MAX_FORMAT_FIELDS {
        return Err(bad("it lists too many fields"));
    }
    if names.iter().any(String::is_empty) {
        return Err(bad("it has an empty field name"));
    }
    if (1..names.len()).any(|at| names[..at].contains(&names[at])) {
        return Err(bad("it lists a field twice"));
    }
    let find = |name: &str| names.iter().position(|found| found == name);
    let (Some(start), Some(end), Some(text)) = (find("start"), find("end"), find("text")) else {
        return Err(bad("it lacks Start, End or Text"));
    };
    if text + 1 != names.len() {
        return Err(bad("Text is not the last field"));
    }
    Ok(EventFormat {
        fields: names.len(),
        start,
        end,
        style: find("style"),
        layer: find("layer"),
        effect: find("effect"),
    })
}

fn flatten(spans: &[Span]) -> String {
    spans
        .iter()
        .filter_map(|span| match span {
            Span::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn has_text(spans: &[Span]) -> bool {
    spans
        .iter()
        .any(|span| matches!(span, Span::Text(text) if !text.trim().is_empty()))
}

fn event(
    rest: &str,
    format: &EventFormat,
    number: usize,
    comment: bool,
    captions: &mut Captions,
) -> Result<(), CaptionError> {
    let parts: Vec<&str> = rest.splitn(format.fields, ',').collect();
    if parts.len() < format.fields {
        return Err(CaptionError::ShortEvent {
            line: number,
            expected: format.fields,
        });
    }
    let time = |at: usize| {
        timestamp::parse_ass(parts[at].trim()).ok_or_else(|| CaptionError::BadTiming {
            line: number,
            text: rest.chars().take(80).collect(),
        })
    };
    let (start, end) = (time(format.start)?, time(format.end)?);
    let text = parts[format.fields - 1];
    if comment {
        captions.count(Construct::Comment);
        let mut scratch = Captions::default();
        let source = text.to_owned();
        let text = flatten(&parse_ass_text(text, number, &mut scratch)?);
        return captions.push_comment(Comment {
            before: captions.cues.len(),
            start,
            end,
            text,
            source,
        });
    }
    if let Some(style) = format.style.map(|at| parts[at].trim()) {
        if !style.is_empty()
            && !style
                .trim_start_matches('*')
                .eq_ignore_ascii_case("default")
        {
            captions.count(Construct::StyleName);
        }
    }
    if format.layer.is_some_and(|at| {
        parts[at]
            .trim()
            .parse::<i64>()
            .is_ok_and(|layer| layer != 0)
    }) {
        captions.count(Construct::Layer);
    }
    if format.effect.is_some_and(|at| !parts[at].trim().is_empty()) {
        captions.count(Construct::Fade);
    }
    let spans = parse_ass_text(text, number, captions)?;
    if !text.is_empty() && !has_text(&spans) {
        captions.count(Construct::TextlessEvent);
        return Ok(());
    }
    captions.push(Cue { start, end, spans })
}

pub fn parse_ass(text: &str) -> Result<Captions, CaptionError> {
    let lines = normalized_lines(text);
    let mut captions = Captions::default();
    let mut section = Section::Outside;
    let mut sections = 0;
    let mut styles = 0;
    let mut format: Option<EventFormat> = None;
    let mut has_events = false;
    for (at, raw) in lines.iter().enumerate() {
        let (number, line) = (at + 1, raw.trim());
        if line.is_empty() {
            continue;
        }
        if line.starts_with(';') {
            captions.count(Construct::ScriptInfo);
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            sections += 1;
            if sections > MAX_SECTIONS {
                return Err(CaptionError::TooManySections {
                    limit: MAX_SECTIONS,
                });
            }
            section = match line[1..line.len() - 1].trim().to_ascii_lowercase().as_str() {
                "script info" => Section::Info,
                "v4+ styles" | "v4 styles" => Section::Styles,
                "events" => {
                    has_events = true;
                    format = None;
                    Section::Events
                }
                _ => {
                    captions.count(Construct::EmbeddedSection);
                    Section::Other
                }
            };
            continue;
        }
        match section {
            Section::Info if line.contains(':') => captions.count(Construct::ScriptInfo),
            Section::Styles if field(line, "style:").is_some() => {
                styles += 1;
                if styles > MAX_STYLES {
                    return Err(CaptionError::TooManyStyles { limit: MAX_STYLES });
                }
                captions.count(Construct::StyleDefinition);
            }
            Section::Events => {
                if let Some(rest) = field(line, "format:") {
                    format = Some(event_format(rest, number)?);
                } else if let Some((rest, comment)) = field(line, "dialogue:")
                    .map(|rest| (rest, false))
                    .or_else(|| field(line, "comment:").map(|rest| (rest, true)))
                {
                    let format = format
                        .as_ref()
                        .ok_or(CaptionError::EventBeforeFormat { line: number })?;
                    event(rest, format, number, comment, &mut captions)?;
                } else if line.contains(':') {
                    captions.count(Construct::EmbeddedSection);
                }
            }
            _ => {}
        }
    }
    if !has_events {
        return Err(CaptionError::NotAss);
    }
    Ok(captions)
}

fn header(variant: AssVariant) -> &'static str {
    match variant {
        AssVariant::Ass => concat!(
            "[Script Info]\nScriptType: v4.00+\nPlayResX: 384\nPlayResY: 288\nWrapStyle: 0\n",
            "ScaledBorderAndShadow: yes\n\n[V4+ Styles]\n",
            "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, ",
            "BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, ",
            "BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n",
            "Style: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,",
            "100,100,0,0,1,2,2,2,10,10,10,1\n\n[Events]\n",
            "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        ),
        AssVariant::Ssa => concat!(
            "[Script Info]\nScriptType: v4.00\nPlayResX: 384\nPlayResY: 288\nWrapStyle: 0\n\n",
            "[V4 Styles]\n",
            "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, ",
            "BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, ",
            "MarginR, MarginV, AlphaLevel, Encoding\n",
            "Style: Default,Arial,20,16777215,255,0,0,0,0,1,2,2,2,10,10,10,0,1\n\n[Events]\n",
            "Format: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        ),
    }
}

fn event_text(spans: &[Span]) -> String {
    if !has_text(spans) {
        return String::new();
    }
    nonempty_lines(&write_ass_text(spans)).replace('\n', "\\N")
}

pub fn write_ass(captions: &Captions, variant: AssVariant) -> Result<String, CaptionError> {
    let first = match variant {
        AssVariant::Ass => "0",
        AssVariant::Ssa => "Marked=0",
    };
    let mut out = String::from(header(variant));
    let mut comments = captions.comments.iter().peekable();
    let line = |kind: &str, start: u64, end: u64, text: String, number: usize| {
        let time = |at: u64| {
            timestamp::format_ass(at).ok_or_else(|| CaptionError::BeyondAssRange {
                cue: number,
                at: timestamp::format_vtt(at),
            })
        };
        Ok::<_, CaptionError>(format!(
            "{kind}: {first},{},{},Default,,0,0,0,,{text}\n",
            time(start)?,
            time(end)?
        ))
    };
    for index in 0..=captions.cues.len() {
        while let Some(comment) = comments.next_if(|comment| comment.before <= index) {
            out.push_str(&line(
                "Comment",
                comment.start,
                comment.end,
                comment.source.clone(),
                index + 1,
            )?);
        }
        if let Some(cue) = captions.cues.get(index) {
            out.push_str(&line(
                "Dialogue",
                cue.start,
                cue.end,
                event_text(&cue.spans),
                index + 1,
            )?);
        }
    }
    Ok(out)
}
