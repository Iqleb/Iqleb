use super::lrc::has_word_timestamp;
use super::markup::{parse_srt_text, text_lines, write_lrc_text, write_srt_text};
use super::microdvd::{brace, read_back};
use super::model::{Captions, Construct, Span, LRC_LAST_CUE_MS};
use super::sbv;
use super::ttml_write::unwritable_characters;
use crate::note::{Note, NoteDetail, NoteKind};

fn cues(count: u64) -> String {
    match count {
        1 => "1 cue".to_owned(),
        count => format!("{count} cues"),
    }
}

fn rounded_cues(captions: &Captions, ends: bool) -> u64 {
    captions
        .cues
        .iter()
        .filter(|cue| cue.start % 10 != 0 || (ends && cue.end % 10 != 0))
        .count() as u64
}

fn timing_note(key: &str, count: u64, text: String) -> Note {
    Note::new(
        text,
        NoteDetail {
            key: Some(key.to_owned()),
            count: Some(count),
            ..NoteDetail::new(NoteKind::CaptionTimingKept)
        },
    )
}

fn lrc_target_losses(captions: &Captions) -> Vec<(Construct, u64)> {
    let joined = captions
        .cues
        .iter()
        .filter(|cue| text_lines(&cue.spans).len() > 1)
        .count() as u64;
    [
        (Construct::EndTime, captions.cues.len() as u64),
        (Construct::JoinedLines, joined),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .collect()
}

fn reads_as_markup(spans: &[Span], target: &str) -> bool {
    let lines = text_lines(spans);
    match target {
        "SRT" => {
            let found = parse_srt_text(&write_srt_text(spans), &mut Captions::default());
            text_lines(&found) != lines
        }
        "MicroDVD" => lines.iter().any(|line| brace(line).is_some()),
        "LRC" => has_word_timestamp(&write_lrc_text(spans)),
        "SBV" => lines
            .iter()
            .flat_map(|line| line.split('\r'))
            .any(|line| sbv::timing(line).is_some()),
        _ => false,
    }
}

fn text_as_markup(captions: &Captions, target: &str) -> Option<Note> {
    let count = captions
        .cues
        .iter()
        .filter(|cue| reads_as_markup(&cue.spans, target))
        .count() as u64;
    let example = match target {
        "SRT" => "<b>",
        "LRC" => "<00:05.00>",
        "SBV" => "0:00:07.000,0:00:08.000",
        _ => "{y:b}",
    };
    (count > 0).then(|| {
        Note::new(
            format!(
                "{target} cannot mark text such as {example} as plain text: {} will lose such text when the file is read.",
                cues(count)
            ),
            NoteDetail {
                key: Some(target.to_owned()),
                count: Some(count),
                ..NoteDetail::new(NoteKind::CaptionTextAsMarkup)
            },
        )
    })
}

fn microdvd_bars(captions: &Captions, target: &str) -> Option<Note> {
    if target != "MicroDVD" {
        return None;
    }
    let count = captions
        .cues
        .iter()
        .filter(|cue| {
            cue.spans
                .iter()
                .any(|span| matches!(span, Span::Text(text) if text.contains('|')))
        })
        .count() as u64;
    (count > 0).then(|| {
        Note::new(
            format!(
                "MicroDVD uses | for line breaks and replaces | with ¦ in the text of {}.",
                cues(count)
            ),
            NoteDetail {
                key: Some("MicroDVD-line-break".to_owned()),
                count: Some(count),
                ..NoteDetail::new(NoteKind::CaptionTextAsMarkup)
            },
        )
        .with_refusal_advice(
            "MicroDVD would replace | with ¦. Use SRT or WebVTT to keep literal bars.",
        )
    })
}

fn lrc_source_notes(captions: &Captions) -> Vec<Note> {
    let count = captions.cues.len() as u64;
    let mut notes = Vec::new();
    if let Some(offset) = captions.offset.filter(|offset| *offset != 0) {
        let direction = if offset > 0 { "earlier" } else { "later" };
        notes.push(timing_note(
            "offset",
            count,
            format!(
                "[offset:{offset}] applied: every time moved {direction} by {} ms.",
                offset.unsigned_abs()
            ),
        ));
    }
    if captions.clamped > 0 {
        notes.push(timing_note(
            "offset-clamped",
            captions.clamped,
            format!(
                "{} would start before 0:00 after the offset and start at 0:00 instead.",
                cues(captions.clamped)
            ),
        ));
    }
    if count > 0 {
        notes.push(timing_note(
            "derived-end",
            count,
            format!(
                "LRC cues have a start only: each one ends where the next later cue starts, and the last one lasts {} seconds.",
                LRC_LAST_CUE_MS / 1000
            ),
        ));
    }
    notes
}

pub fn caption_notes(captions: &Captions, target: &str) -> Vec<Note> {
    let keeps_comments = matches!(target, "WebVTT" | "ASS" | "SSA");
    let lrc = target == "LRC";
    let centiseconds = matches!(target, "ASS" | "SSA" | "LRC");
    let mut losses: Vec<(Construct, u64)> = captions
        .constructs()
        .into_iter()
        .filter(|(construct, _)| {
            (!construct.carried() || lrc || target == "SBV")
                && !(keeps_comments && *construct == Construct::Comment)
        })
        .collect();
    if lrc {
        losses.extend(lrc_target_losses(captions));
    }
    if target == "TTML" {
        let count = unwritable_characters(captions);
        losses.extend((count > 0).then_some((Construct::ControlCharacter, count)));
    }
    let dropped = losses.into_iter().map(|(construct, count)| {
        Note::new(
            format!(
                "{target} has no counterpart for {}: {count} left out; the cue text is kept.",
                construct.label()
            ),
            NoteDetail {
                key: Some(construct.key().to_owned()),
                count: Some(count),
                ..NoteDetail::new(NoteKind::CaptionConstructsDropped)
            },
        )
    });
    let timing = captions.timing_issues().into_iter().map(|(issue, count)| {
        timing_note(
            issue.key(),
            count,
            format!(
                "Cues that {}: {count}; their times are written as the input gives them.",
                issue.label()
            ),
        )
    });
    let rounded = Some(rounded_cues(captions, !lrc))
        .filter(|count| centiseconds && *count > 0)
        .map(|count| {
            Note::new(
                format!(
                    "{target} keeps times to the centisecond: {} had a time rounded to the nearest centisecond.",
                    cues(count)
                ),
                NoteDetail {
                    key: Some("centisecond".to_owned()),
                    count: Some(count),
                    ..NoteDetail::new(NoteKind::CaptionTimesRounded)
                },
            )
        });
    let source = if captions.open_ended && !lrc {
        lrc_source_notes(captions)
    } else {
        Vec::new()
    };
    dropped
        .chain(text_as_markup(captions, target))
        .chain(microdvd_bars(captions, target))
        .chain(timing)
        .chain(rounded)
        .chain(source)
        .collect()
}

pub fn frame_rounding_note(captions: &Captions, rate: f64) -> Option<Note> {
    let moved = |at| read_back(at, rate) != at;
    let count = captions
        .cues
        .iter()
        .filter(|cue| moved(cue.start) || moved(cue.end))
        .count() as u64;
    (count > 0).then(|| {
        Note::new(
            format!(
                "MicroDVD keeps times to the frame: {} had a time rounded to the nearest frame.",
                cues(count)
            ),
            NoteDetail {
                key: Some("frame".to_owned()),
                count: Some(count),
                ..NoteDetail::new(NoteKind::CaptionTimesRounded)
            },
        )
    })
}

pub fn plain_text_notes(captions: &Captions, empty: bool) -> Vec<Note> {
    let removed = captions.constructs().into_iter().map(|(construct, count)| {
        Note::new(
            format!(
                "Plain text has no counterpart for {}: {count} left out; the cue text is kept.",
                construct.label()
            ),
            NoteDetail {
                key: Some(construct.key().to_owned()),
                count: Some(count),
                ..NoteDetail::new(NoteKind::CaptionConstructsDropped)
            },
        )
    });
    let empty = empty.then(|| {
        Note::new(
            "The captions hold no cue text; the output is empty.".to_owned(),
            NoteDetail::new(NoteKind::CaptionTextEmpty),
        )
    });
    removed.chain(empty).collect()
}
