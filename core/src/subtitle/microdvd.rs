use super::error::CaptionError;
use super::markup::push_text;
use super::model::{Captions, Construct, Cue, Span, Style};
use super::srt::Lines;
use super::timestamp::{format_sbv, frames_to_millis, millis_to_frames};

const MAX_FRAME_DIGITS: usize = 10;
const MAX_FRAME_RATE: f64 = 1000.0;
const ROUNDED_FROM_RATE: f64 = 10.0;

#[cfg(test)]
thread_local! {
    static STYLE_STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn valid_rate(rate: f64) -> bool {
    rate.is_finite() && rate > 0.0 && rate <= MAX_FRAME_RATE
}

pub(super) fn brace(text: &str) -> Option<(&str, &str)> {
    text.strip_prefix('{')?.split_once('}')
}

fn frames(text: &str) -> Option<u64> {
    (1..=MAX_FRAME_DIGITS).contains(&text.len()).then_some(())?;
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then_some(())?;
    text.parse().ok()
}

fn entry(line: &str) -> Option<(u64, u64, &str)> {
    let (start, rest) = brace(line)?;
    let (end, text) = brace(rest)?;
    Some((frames(start)?, frames(end)?, text))
}

fn declared_rate(start: u64, end: u64, text: &str) -> Option<f64> {
    let rate: f64 = text.trim().replace(',', ".").parse().ok()?;
    (start == end && valid_rate(rate)).then_some(rate)
}

fn style_letters(letters: &str) -> Vec<Style> {
    letters
        .chars()
        .filter_map(|letter| match letter.to_ascii_lowercase() {
            'i' => Some(Style::Italic),
            'b' => Some(Style::Bold),
            'u' => Some(Style::Underline),
            _ => None,
        })
        .collect()
}

fn add_new(styles: &mut Vec<Style>, found: &[Style]) {
    for style in found {
        if !styles.contains(style) {
            styles.push(*style);
        }
    }
}

fn parse_lines(text: &str, captions: &mut Captions) -> Vec<Span> {
    let mut whole: Vec<Style> = Vec::new();
    let mut lines: Vec<(Vec<Style>, &str)> = Vec::new();
    for raw in text.split('|') {
        let mut rest = raw;
        let mut styles = Vec::new();
        while let Some((tag, after)) = brace(rest) {
            rest = after;
            let Some((kind, value)) = tag.split_once(':') else {
                captions.count(Construct::UnknownTag);
                continue;
            };
            match kind {
                "y" | "Y" => {
                    let found = style_letters(value);
                    for style in &found {
                        captions.count(style.construct());
                    }
                    match kind {
                        "Y" => add_new(&mut whole, &found),
                        _ => add_new(&mut styles, &found),
                    }
                }
                "c" | "C" => captions.count(Construct::Colour),
                "f" | "F" | "s" | "S" => captions.count(Construct::FontOverride),
                "p" | "P" => captions.count(Construct::PositionTag),
                _ => captions.count(Construct::UnknownTag),
            }
        }
        lines.push((styles, rest));
    }
    let mut spans = Vec::new();
    for (index, (styles, line)) in lines.iter().enumerate() {
        if index > 0 {
            push_text(&mut spans, "\n");
        }
        let mut applied = whole.clone();
        #[cfg(test)]
        STYLE_STEPS.with(|steps| steps.set(steps.get() + (whole.len() + styles.len()) as u64));
        add_new(&mut applied, styles);
        for style in &applied {
            spans.push(Span::Open(*style));
        }
        push_text(&mut spans, line);
        for style in applied.iter().rev() {
            spans.push(Span::Close(*style));
        }
    }
    spans
}

pub fn parse_microdvd(text: &str, frame_rate: Option<f64>) -> Result<Captions, CaptionError> {
    let mut captions = Captions::default();
    let mut rate = frame_rate.filter(|rate| valid_rate(*rate));
    let mut first = true;
    for (index, line) in Lines::new(text).enumerate() {
        let line = line.trim_start_matches('\u{feff}');
        if line.trim().is_empty() {
            continue;
        }
        let (start, end, body) =
            entry(line).ok_or(CaptionError::BadMicroDvd { line: index + 1 })?;
        if std::mem::take(&mut first) {
            if let Some(declared) = declared_rate(start, end, body) {
                rate = Some(declared);
                continue;
            }
        }
        let rate = rate.ok_or(CaptionError::FrameRateRequired { writing: false })?;
        let spans = parse_lines(body, &mut captions);
        captions.push(Cue {
            start: frames_to_millis(start, rate),
            end: frames_to_millis(end, rate),
            spans,
        })?;
    }
    Ok(captions)
}

fn line_prefix(italic: bool, bold: bool, underline: bool) -> String {
    let letters: String = [(italic, 'i'), (bold, 'b'), (underline, 'u')]
        .into_iter()
        .filter_map(|(on, letter)| on.then_some(letter))
        .collect();
    match letters.is_empty() {
        true => String::new(),
        false => format!("{{y:{letters}}}"),
    }
}

fn write_lines(spans: &[Span]) -> String {
    let mut lines: Vec<(String, [bool; 3])> = vec![(String::new(), [false; 3])];
    let mut active = [0u32; 3];
    for span in spans {
        match span {
            Span::Open(style) => active[*style as usize] += 1,
            Span::Close(style) => {
                active[*style as usize] = active[*style as usize].saturating_sub(1)
            }
            Span::Text(text) => {
                for (at, piece) in text.split('\n').enumerate() {
                    if at > 0 {
                        lines.push((String::new(), [false; 3]));
                    }
                    let (line, styled) = lines.last_mut().expect("a line is always open");
                    line.push_str(&piece.replace('|', "\u{a6}"));
                    if !piece.trim().is_empty() {
                        for (flag, count) in styled.iter_mut().zip(active) {
                            *flag |= count > 0;
                        }
                    }
                }
            }
        }
    }
    lines
        .into_iter()
        .filter(|(line, _)| !line.trim().is_empty())
        .map(|(line, [italic, bold, underline])| line_prefix(italic, bold, underline) + line.trim())
        .collect::<Vec<_>>()
        .join("|")
}

fn written_rate(rate: f64) -> f64 {
    if rate < ROUNDED_FROM_RATE {
        rate
    } else {
        (rate * 1e6).round() / 1e6
    }
}

pub(super) fn read_back(at: u64, rate: f64) -> u64 {
    frames_to_millis(millis_to_frames(at, rate), written_rate(rate))
}

pub fn write_microdvd(
    captions: &Captions,
    frame_rate: Option<f64>,
) -> Result<String, CaptionError> {
    let rate = frame_rate
        .filter(|rate| valid_rate(*rate))
        .ok_or(CaptionError::FrameRateRequired { writing: true })?;
    let mut out = format!("{{1}}{{1}}{}\n", written_rate(rate));
    for (index, cue) in captions.cues.iter().enumerate() {
        let frame = |at| {
            let frame = millis_to_frames(at, rate).to_string();
            (frame.len() <= MAX_FRAME_DIGITS)
                .then_some(frame)
                .ok_or_else(|| CaptionError::BeyondMicroDvdRange {
                    cue: index + 1,
                    at: format_sbv(at),
                })
        };
        out.push_str(&format!(
            "{{{}}}{{{}}}{}\n",
            frame(cue.start)?,
            frame(cue.end)?,
            write_lines(&cue.spans)
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod steps_tests;
