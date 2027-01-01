use super::error::CaptionError;
use super::markup::{parse_srt_text, write_srt_text};
use super::model::{Captions, Construct, Cue};
use super::timestamp;

pub(super) fn normalized_lines(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(str::to_owned)
        .collect()
}

pub(super) struct Lines<'a> {
    rest: Option<&'a str>,
}

impl<'a> Lines<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self { rest: Some(text) }
    }

    pub(super) fn rest(&self) -> &'a str {
        self.rest.unwrap_or("")
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let text = self.rest?;
        match text.find(['\r', '\n']) {
            Some(at) => {
                let ending = if text[at..].starts_with("\r\n") { 2 } else { 1 };
                self.rest = Some(&text[at + ending..]);
                Some(&text[..at])
            }
            None => {
                self.rest = None;
                Some(text)
            }
        }
    }
}

pub(super) fn unix_newlines(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('\r') {
        std::borrow::Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

pub(super) fn blocks(
    text: &str,
    first_line: usize,
    blank: fn(&str) -> bool,
) -> impl Iterator<Item = (usize, &str)> {
    let mut lines = Lines::new(text);
    let mut number = first_line;
    std::iter::from_fn(move || {
        let (start, line) = loop {
            let start = text.len() - lines.rest().len();
            let line = lines.next()?;
            number += 1;
            if !blank(line) {
                break (start, line);
            }
        };
        let first = number;
        let mut end = start + line.len();
        loop {
            let at = text.len() - lines.rest().len();
            match lines.next() {
                Some(line) if !blank(line) => {
                    number += 1;
                    end = at + line.len();
                }
                Some(_) => {
                    number += 1;
                    break;
                }
                None => break,
            }
        }
        Some((first, &text[start..end]))
    })
}

pub(super) fn split_cues(
    block: &str,
    timed: fn(&str) -> bool,
    numbered: bool,
) -> impl Iterator<Item = &str> {
    let mut lines = Lines::new(block);
    let mut seen = false;
    let mut start = Some(0);
    let mut number_at = None;
    std::iter::from_fn(move || {
        let cue_start = start?;
        loop {
            let at = block.len() - lines.rest().len();
            let Some(line) = lines.next() else {
                start = None;
                return Some(&block[cue_start..]);
            };
            let starts_cue = timed(line);
            let next_start = number_at.unwrap_or(at);
            number_at = (numbered && is_cue_number(line)).then_some(at);
            if starts_cue && seen {
                start = Some(next_start);
                return Some(block[cue_start..next_start].trim_end_matches(['\r', '\n']));
            }
            seen |= starts_cue || line.contains("-->");
        }
    })
}

fn is_cue_number(line: &str) -> bool {
    let line = line.trim();
    !line.is_empty() && line.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) fn is_timing_line(
    line: &str,
    parse: fn(&str) -> Option<u64>,
    space: fn(char) -> bool,
) -> bool {
    line.contains("-->")
        && timing_split(line, 0, parse, space)
            .is_ok_and(|(_, _, extra)| extra.split(space).all(is_setting))
}

fn is_setting(word: &str) -> bool {
    word.is_empty() || word.contains(':')
}

pub(super) fn starts_srt_cue(line: &str) -> bool {
    is_timing_line(line, timestamp::parse_srt, char::is_whitespace)
}

pub(super) fn timing(
    line: &str,
    number: usize,
    parse: fn(&str) -> Option<u64>,
) -> Result<(u64, u64, String), CaptionError> {
    timing_split(line, number, parse, char::is_whitespace)
}

pub(super) fn timing_split(
    line: &str,
    number: usize,
    parse: fn(&str) -> Option<u64>,
    space: fn(char) -> bool,
) -> Result<(u64, u64, String), CaptionError> {
    let bad = || CaptionError::BadTiming {
        line: number,
        text: line.chars().take(80).collect(),
    };
    let (start, rest) = line.split_once("-->").ok_or_else(bad)?;
    let rest = rest.trim_start_matches(space);
    let (end, extra) = rest.split_once(space).unwrap_or((rest, ""));
    let start = parse(start.trim_matches(space)).ok_or_else(bad)?;
    let end = parse(end).ok_or_else(bad)?;
    Ok((start, end, extra.trim_matches(space).to_owned()))
}

pub fn parse_srt(text: &str) -> Result<Captions, CaptionError> {
    let mut captions = Captions::default();
    let cues = blocks(text, 0, |line| line.trim().is_empty()).flat_map(|(number, block)| {
        split_cues(block, starts_srt_cue, true).map(move |cue| (number, cue))
    });
    for (number, block) in cues {
        let mut lines = Lines::new(block);
        let first = lines.next().unwrap_or_default();
        let numbered = first.trim().bytes().all(|byte| byte.is_ascii_digit());
        let timing_line = if numbered { lines.next() } else { Some(first) };
        let line = number + usize::from(numbered);
        let timing_line = timing_line
            .filter(|line| line.contains("-->"))
            .ok_or(CaptionError::MissingTiming { line: number })?;
        let (start, end, extra) = timing(timing_line, line, timestamp::parse_srt)?;
        if !extra.is_empty() {
            captions.count(Construct::Coordinates);
        }
        let spans = parse_srt_text(&unix_newlines(lines.rest()), &mut captions);
        captions.push(Cue { start, end, spans })?;
    }
    Ok(captions)
}

fn text_in_one_cue(text: String) -> String {
    if !Lines::new(&text).any(starts_srt_cue) {
        return text;
    }
    let unused = ["i", "b", "u"]
        .into_iter()
        .find(|tag| !text.contains(&format!("<{tag}>")))
        .unwrap_or("i");
    Lines::new(&text)
        .filter(|line| !line.trim().is_empty())
        .map(|line| match starts_srt_cue(line) {
            true => format!("<{unused}></{unused}>{line}"),
            false => line.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn write_srt(captions: &Captions) -> Result<String, CaptionError> {
    let mut out = String::new();
    for (index, cue) in captions.cues.iter().enumerate() {
        let format = |at: u64| {
            timestamp::format_srt(at).ok_or_else(|| CaptionError::BeyondSrtRange {
                cue: index + 1,
                at: timestamp::format_vtt(at),
            })
        };
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}\n{} --> {}\n",
            index + 1,
            format(cue.start)?,
            format(cue.end)?
        ));
        let text = text_in_one_cue(write_srt_text(&cue.spans));
        if !text.is_empty() {
            out.push_str(&text);
            out.push('\n');
        }
    }
    Ok(out)
}
