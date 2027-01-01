use super::error::CaptionError;
use super::markup::{parse_vtt_text, write_vtt_text};
use super::model::{Captions, Construct, Cue};
use super::srt::{blocks, is_timing_line, split_cues, timing_split, unix_newlines, Lines};
use super::timestamp;

fn keyword(line: &str, word: &str) -> bool {
    line.strip_prefix(word)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

fn starts_cue(line: &str) -> bool {
    is_timing_line(line, timestamp::parse_vtt, |c| c.is_ascii_whitespace())
}

fn never_splits(_: &str) -> bool {
    false
}

pub fn parse_vtt(text: &str) -> Result<Captions, CaptionError> {
    let mut lines = Lines::new(text);
    let signature = lines.next().unwrap_or_default();
    if !keyword(signature, "WEBVTT") {
        return Err(CaptionError::NotWebVtt);
    }
    let mut captions = Captions::default();
    if !signature[6..].trim().is_empty() {
        captions.count(Construct::HeaderText);
    }
    let mut body = 1;
    loop {
        let before = lines.rest();
        match lines.next() {
            Some(line) if !line.is_empty() && !line.contains("-->") => {
                captions.count(Construct::HeaderText);
                body += 1;
            }
            _ => {
                lines = Lines::new(before);
                break;
            }
        }
    }
    let cues = blocks(lines.rest(), body, str::is_empty).flat_map(|(number, block)| {
        let is_note = Lines::new(block)
            .next()
            .is_some_and(|first| keyword(first, "NOTE"));
        let timed = if is_note { never_splits } else { starts_cue };
        split_cues(block, timed, true).map(move |cue| (number, cue))
    });
    for (number, block) in cues {
        let mut block_lines = Lines::new(block);
        let first = block_lines.next().unwrap_or_default();
        let after_first = block_lines.rest();
        let second = block_lines.next();
        let after_second = block_lines.rest();
        let timed = [Some(first), second]
            .iter()
            .position(|line| line.is_some_and(|line| line.contains("-->")));
        let construct = match timed {
            None if keyword(first, "NOTE") => Some(Construct::NoteBlock),
            None if keyword(first, "STYLE") => Some(Construct::StyleBlock),
            None if keyword(first, "REGION") => Some(Construct::RegionBlock),
            None => Some(Construct::UntimedBlock),
            Some(_) if keyword(first, "NOTE") => Some(Construct::NoteBlock),
            Some(_) => None,
        };
        if let Some(construct) = construct {
            captions.count(construct);
            continue;
        }
        let at = timed.unwrap_or_default();
        if at == 1 {
            captions.count(Construct::CueId);
        }
        let (timing_line, body_text) = if at == 0 {
            (first, after_first)
        } else {
            (second.unwrap_or_default(), after_second)
        };
        let (start, end, settings) =
            timing_split(timing_line, number + at, timestamp::parse_vtt, |c| {
                c.is_ascii_whitespace()
            })?;
        if !settings.is_empty() {
            captions.count(Construct::CueSettings);
        }
        let spans = parse_vtt_text(&unix_newlines(body_text), &mut captions);
        captions.push(Cue { start, end, spans })?;
    }
    Ok(captions)
}

pub fn write_vtt(captions: &Captions) -> Result<String, CaptionError> {
    let mut out = String::from("WEBVTT\n");
    let mut comments = captions.comments.iter().peekable();
    for (index, cue) in captions.cues.iter().enumerate() {
        let format = |at: u64| {
            timestamp::format_vtt_cue(at).ok_or_else(|| CaptionError::BeyondVttRange {
                cue: index + 1,
                at: timestamp::format_vtt(at),
            })
        };
        while let Some(comment) = comments.next_if(|comment| comment.before <= index) {
            write_note(&mut out, &comment.text);
        }
        out.push_str(&format!(
            "\n{} --> {}\n",
            format(cue.start)?,
            format(cue.end)?
        ));
        let text = write_vtt_text(&cue.spans);
        if !text.is_empty() {
            out.push_str(&text);
            out.push('\n');
        }
    }
    for comment in comments {
        write_note(&mut out, &comment.text);
    }
    Ok(out)
}

fn write_note(out: &mut String, text: &str) {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if !lines.is_empty() {
        out.push_str("\nNOTE ");
        out.push_str(&lines.join("\n").replace("-->", "-- >"));
        out.push('\n');
    }
}
