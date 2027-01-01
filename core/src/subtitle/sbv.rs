use super::error::CaptionError;
use super::model::{Captions, Cue, Span};
use super::plain::cue_text;
use super::srt::{blocks, split_cues, unix_newlines, Lines};
use super::timestamp;

pub(super) fn timing(line: &str) -> Option<(u64, u64)> {
    let (start, end) = line.split_once(',')?;
    Some((
        timestamp::parse_sbv(start.trim())?,
        timestamp::parse_sbv(end.trim())?,
    ))
}

pub fn parse_sbv(text: &str) -> Result<Captions, CaptionError> {
    let mut captions = Captions::default();
    let cues = blocks(text, 0, |line| line.trim().is_empty()).flat_map(|(number, block)| {
        split_cues(block, |line| timing(line).is_some(), false).map(move |cue| (number, cue))
    });
    for (number, block) in cues {
        let mut lines = Lines::new(block);
        let line = lines.next().unwrap_or_default();
        let (start, end) = timing(line).ok_or_else(|| CaptionError::BadTiming {
            line: number,
            text: line.chars().take(80).collect(),
        })?;
        let body = unix_newlines(lines.rest());
        let spans = match body.is_empty() {
            true => Vec::new(),
            false => vec![Span::Text(body.into_owned())],
        };
        captions.push(Cue { start, end, spans })?;
    }
    Ok(captions)
}

pub fn write_sbv(captions: &Captions) -> Result<String, CaptionError> {
    let mut out = String::new();
    for (index, cue) in captions.cues.iter().enumerate() {
        let format = |at| timestamp::within_clock_range(index + 1, at, timestamp::format_sbv);
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&format!("{},{}\n", format(cue.start)?, format(cue.end)?));
        let text = cue_text(cue);
        if !text.is_empty() {
            out.push_str(&text);
            out.push('\n');
        }
    }
    Ok(out)
}
