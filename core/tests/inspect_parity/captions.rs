use super::support::{converted_with_report as converted, file};
use std::path::Path;

use iqleb_core::{inspect, InputFormat, OutputFormat, SubtitleInspection};

const SRT: &str = "1\n00:00:01,000 --> 00:00:02,500\n<i>one</i>\n\n2\n00:00:03,000 --> 00:00:04,000\ntwo\nlines\n\n3\n01:00:05,250 --> 01:00:06,000\nthree\n";

const VTT: &str = "WEBVTT\n\nNOTE not a cue\n\nSTYLE\n::cue { color: red }\n\nfirst\n00:01.000 --> 00:02.500 align:start\n<i>one</i>\n\n00:00:03.000 --> 00:00:04.000\ntwo\nlines\n\n01:00:05.250 --> 01:00:06.000\nthree\n";

const ASS: &str = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize\nStyle: Default,Arial,20\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nComment: 0,0:00:00.00,0:00:09.00,Default,,0,0,0,,not a cue\nDialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,{\\i1}one{\\i0}\nDialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,two\\Nlines\nDialogue: 0,1:00:05.25,1:00:06.00,Default,,0,0,0,,three\n";

const SSA: &str = "[Script Info]\nScriptType: v4.00\n\n[V4 Styles]\nFormat: Name, Fontname, Fontsize\nStyle: Default,Arial,20\n\n[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,0:00:01.00,0:00:02.50,Default,,0,0,0,,{\\i1}one{\\i0}\nDialogue: Marked=0,0:00:03.00,0:00:04.00,Default,,0,0,0,,two\\Nlines\nDialogue: Marked=0,1:00:05.25,1:00:06.00,Default,,0,0,0,,three\n";

const LRC: &str = "[ar:someone]\n[ti:song]\n[00:01.00]one\n[00:03.00]two\n[60:05.25]three\n";

const TIMED: [OutputFormat; 6] = [
    OutputFormat::Srt,
    OutputFormat::Vtt,
    OutputFormat::Ass,
    OutputFormat::Ssa,
    OutputFormat::Ttml,
    OutputFormat::Sbv,
];

fn targets(format: InputFormat) -> &'static [OutputFormat] {
    if format == InputFormat::Lrc {
        &TIMED[..2]
    } else {
        &TIMED
    }
}

fn described(input: &Path) -> (InputFormat, SubtitleInspection) {
    let info = inspect(input, None).expect("inspect");
    (info.format, info.subtitle.expect("captions"))
}

fn starts_and_texts(info: &SubtitleInspection) -> Vec<(u64, String)> {
    info.first_cues
        .iter()
        .map(|cue| (cue.start_ms, cue.text.clone()))
        .collect()
}

fn ends(info: &SubtitleInspection) -> Vec<u64> {
    info.first_cues.iter().map(|cue| cue.end_ms).collect()
}

fn assert_rewrites_report_alike(input: &Path, format: InputFormat) {
    let (detected, source) = described(input);
    assert_eq!(detected, format);
    assert_eq!(source.cues, 3);
    for &to in targets(format) {
        if to.extension() == input.extension().expect("extension") {
            continue;
        }
        let (_dir, output, report) = converted(input, to);
        let (written_format, written) = described(&output);
        assert_eq!(written_format.label(), to_label(to));
        assert_eq!(report.rows, source.cues as u64, "{to:?}");
        assert_eq!(written.cues, source.cues, "{to:?}");
        assert_eq!(
            (written.first_ms, written.last_ms),
            (source.first_ms, source.last_ms),
            "{to:?}"
        );
        assert_eq!(
            starts_and_texts(&written),
            starts_and_texts(&source),
            "{to:?}"
        );
        assert_eq!(ends(&written), ends(&source), "{to:?}");
    }
    if matches!(format, InputFormat::Srt | InputFormat::Vtt) {
        let (_dir, lyrics, report) = converted(input, OutputFormat::Lrc);
        let written = described(&lyrics).1;
        assert_eq!(report.rows, source.cues as u64);
        assert_eq!(written.cues, source.cues);
        assert_eq!(written.first_ms, source.first_ms);
    }
}

fn to_label(to: OutputFormat) -> &'static str {
    match to {
        OutputFormat::Srt => InputFormat::Srt,
        OutputFormat::Vtt => InputFormat::Vtt,
        OutputFormat::Ass => InputFormat::Ass,
        OutputFormat::Ssa => InputFormat::Ssa,
        OutputFormat::Ttml => InputFormat::Ttml,
        _ => InputFormat::Sbv,
    }
    .label()
}

fn check(name: &str, text: &str, format: InputFormat) {
    let (_dir, input) = file(name, text.as_bytes());
    assert_rewrites_report_alike(&input, format);
}

#[test]
fn srt_cues() {
    check("a.srt", SRT, InputFormat::Srt);
}

#[test]
fn vtt_cues_beside_notes_and_styles() {
    check("a.vtt", VTT, InputFormat::Vtt);
}

#[test]
fn ass_dialogue_lines_and_not_comments() {
    check("a.ass", ASS, InputFormat::Ass);
}

#[test]
fn ssa_dialogue_lines() {
    check("a.ssa", SSA, InputFormat::Ssa);
}

#[test]
fn lrc_lines_and_not_tags() {
    let (_dir, input) = file("a.lrc", LRC.as_bytes());
    assert_rewrites_report_alike(&input, InputFormat::Lrc);
}

#[test]
fn lrc_line_with_two_times_counts_as_two_cues() {
    let (_dir, input) = file("a.lrc", b"[00:01.00][00:07.00]again\n[00:03.00]once\n");
    let source = described(&input).1;
    assert_eq!(source.cues, 3);
    let (_out, output, report) = converted(&input, OutputFormat::Srt);
    assert_eq!(report.rows, 3);
    assert_eq!(
        starts_and_texts(&described(&output).1),
        starts_and_texts(&source)
    );
}

#[test]
fn a_long_file_counts_every_cue_while_previewing_ten() {
    let text: String = (0..250)
        .map(|n| {
            format!(
                "{}\n00:{:02}:{:02},000 --> 00:{:02}:{:02},500\ncue {n}\n\n",
                n + 1,
                n / 60,
                n % 60,
                n / 60,
                n % 60
            )
        })
        .collect();
    let (_dir, input) = file("a.srt", text.as_bytes());
    let source = described(&input).1;
    assert_eq!(source.cues, 250);
    assert_eq!(source.first_cues.len(), 10);
    let (_out, output, report) = converted(&input, OutputFormat::Vtt);
    assert_eq!(report.rows, 250);
    let written = std::fs::read_to_string(output).expect("output");
    assert_eq!(written.matches(" --> ").count(), 250);
}
