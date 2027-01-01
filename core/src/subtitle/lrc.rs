use super::error::CaptionError;
use super::markup::write_lrc_text;
use super::model::{Captions, Construct, Cue, Span, LRC_LAST_CUE_MS, MAX_CUES};
use super::srt::normalized_lines;
use super::timestamp;

pub const MAX_LRC_LINES: usize = 1_000_000;
pub const MAX_LRC_LINE_BYTES: usize = 4096;
pub const MAX_LRC_CUE_TEXT_BYTES: usize = 32 * 1024 * 1024;

const MAX_BRACKET_BYTES: usize = 64;
const MAX_ID_KEY_BYTES: usize = 16;
const MAX_OFFSET_MS: i64 = 59_999_999;

struct Entry {
    start: u64,
    text: Option<String>,
}

fn bracket(rest: &str) -> Option<(&str, &str)> {
    let tail = rest.strip_prefix('[')?;
    let key = tail.bytes().take_while(u8::is_ascii_alphabetic).count();
    let limit = if key > 0 && tail[key..].starts_with(':') {
        MAX_LRC_LINE_BYTES
    } else {
        MAX_BRACKET_BYTES
    };
    let end = tail
        .as_bytes()
        .iter()
        .take(limit)
        .position(|byte| *byte == b']')?;
    Some((&tail[..end], &tail[end + 1..]))
}

fn id_tag(content: &str) -> Option<(&str, &str)> {
    let (key, value) = content.split_once(':')?;
    ((1..=MAX_ID_KEY_BYTES).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphabetic()))
        .then_some((key, value))
}

pub(super) fn has_word_timestamp(text: &str) -> bool {
    let mut found = Captions::default();
    strip_word_timestamps(text, &mut found);
    !found.constructs().is_empty()
}

fn strip_word_timestamps(text: &str, captions: &mut Captions) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let word_time = tail
            .bytes()
            .take(MAX_BRACKET_BYTES)
            .position(|byte| byte == b'>')
            .filter(|end| {
                tail[1..*end].starts_with(|c: char| c.is_ascii_digit())
                    && timestamp::parse_lrc(&tail[1..*end]).is_some()
            });
        match word_time {
            Some(end) => {
                captions.count(Construct::WordTimestamp);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('<');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

fn set_offset(captions: &mut Captions, line: usize, value: &str) -> Result<(), CaptionError> {
    let bad = || CaptionError::BadOffset {
        line,
        text: value.chars().take(32).collect(),
    };
    let offset: i64 = value
        .trim()
        .parse()
        .ok()
        .filter(|offset: &i64| offset.unsigned_abs() <= MAX_OFFSET_MS.unsigned_abs())
        .ok_or_else(bad)?;
    if captions.offset.is_none() {
        captions.offset = Some(offset);
    } else {
        captions.count(Construct::IdTag);
    }
    Ok(())
}

fn shift(captions: &mut Captions, entries: &mut [Entry]) {
    let offset = captions.offset.unwrap_or(0);
    for entry in entries {
        let shifted = entry.start as i64 - offset;
        entry.start = u64::try_from(shifted).unwrap_or_else(|_| {
            captions.clamped += 1;
            0
        });
    }
}

pub fn parse_lrc(text: &str) -> Result<Captions, CaptionError> {
    let lines = normalized_lines(text);
    if lines.len() > MAX_LRC_LINES {
        return Err(CaptionError::TooManyLines {
            limit: MAX_LRC_LINES,
        });
    }
    let mut captions = Captions::open_ended();
    let mut entries: Vec<Entry> = Vec::new();
    let mut text_bytes = 0usize;
    for (index, line) in lines.iter().enumerate() {
        let number = index + 1;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.len() > MAX_LRC_LINE_BYTES {
            return Err(CaptionError::LineTooLong {
                line: number,
                limit: MAX_LRC_LINE_BYTES,
            });
        }
        let mut starts = Vec::new();
        let mut rest = line;
        let mut tagged = false;
        while let Some((content, after)) = bracket(rest) {
            if content.starts_with(|c: char| c.is_ascii_digit()) {
                match timestamp::parse_lrc(content) {
                    Some(at) => starts.push(at),
                    None if tagged && starts.is_empty() && !content.contains(':') => break,
                    None => {
                        return Err(CaptionError::BadTiming {
                            line: number,
                            text: rest.chars().take(80).collect(),
                        })
                    }
                }
                rest = after;
                continue;
            }
            if let (true, Some((key, value))) = (starts.is_empty(), id_tag(content)) {
                tagged = true;
                if key.eq_ignore_ascii_case("offset") {
                    set_offset(&mut captions, number, value)?;
                } else {
                    if captions.metadata.len() == MAX_LRC_LINES {
                        return Err(CaptionError::TooManyLines {
                            limit: MAX_LRC_LINES,
                        });
                    }
                    captions.count(Construct::IdTag);
                    captions
                        .metadata
                        .push((key.to_ascii_lowercase(), value.trim().to_owned()));
                }
                rest = after.trim_start();
                continue;
            }
            break;
        }
        if tagged && rest.trim_matches(']').is_empty() {
            continue;
        }
        if starts.is_empty() {
            captions.count(Construct::UntimedLine);
            continue;
        }
        let text = strip_word_timestamps(rest, &mut captions);
        if entries.len() + starts.len() > MAX_CUES {
            return Err(CaptionError::TooManyCues { limit: MAX_CUES });
        }
        text_bytes += text.len() * starts.len();
        if text_bytes > MAX_LRC_CUE_TEXT_BYTES {
            return Err(CaptionError::TooMuchText {
                limit: MAX_LRC_CUE_TEXT_BYTES,
            });
        }
        for start in starts {
            if text.is_empty() {
                captions.count(Construct::SilenceMarker);
            }
            entries.push(Entry {
                start,
                text: (!text.is_empty()).then(|| text.clone()),
            });
        }
    }
    shift(&mut captions, &mut entries);
    entries.sort_by_key(|entry| entry.start);
    let mut ends = Vec::new();
    let mut later = None;
    for at in (0..entries.len()).rev() {
        let start = entries[at].start;
        if let Some(next) = entries.get(at + 1).filter(|next| next.start > start) {
            later = Some(next.start);
        }
        ends.push(later.unwrap_or(start.saturating_add(LRC_LAST_CUE_MS)));
    }
    ends.reverse();
    for (entry, end) in entries.into_iter().zip(ends) {
        if let Some(text) = entry.text {
            captions.push(Cue {
                start: entry.start,
                end,
                spans: vec![Span::Text(text)],
            })?;
        }
    }
    Ok(captions)
}

pub fn write_lrc(captions: &Captions) -> Result<String, CaptionError> {
    let mut out = String::new();
    for (key, value) in &captions.metadata {
        out.push_str(&format!("[{key}:{value}]\n"));
    }
    for (index, cue) in captions.cues.iter().enumerate() {
        let at = timestamp::format_lrc(cue.start).ok_or_else(|| CaptionError::BeyondLrcRange {
            cue: index + 1,
            at: timestamp::format_vtt(cue.start),
        })?;
        let text = write_lrc_text(&cue.spans);
        let looks_timed = text
            .strip_prefix('[')
            .is_some_and(|tail| tail.starts_with(|c: char| c.is_ascii_digit()));
        let gap = if looks_timed { " " } else { "" };
        let line = format!("[{at}]{gap}{text}");
        if line.len() > MAX_LRC_LINE_BYTES {
            return Err(CaptionError::LrcLineTooLong {
                cue: index + 1,
                limit: MAX_LRC_LINE_BYTES,
            });
        }
        out.push_str(&line);
        out.push('\n');
    }
    Ok(out)
}
