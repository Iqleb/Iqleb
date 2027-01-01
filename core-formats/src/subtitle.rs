use crate::OutputFormat;

pub const CAPTION_CONSTRUCTS: [&str; 43] = [
    "italic",
    "bold",
    "underline",
    "header-text",
    "cue-id",
    "cue-settings",
    "note-block",
    "style-block",
    "region-block",
    "untimed-block",
    "class-span",
    "voice-span",
    "language-span",
    "ruby",
    "timestamp-tag",
    "style-class",
    "unknown-tag",
    "position-tag",
    "font-tag",
    "coordinates",
    "comment",
    "inline-comment",
    "script-info",
    "style-definition",
    "style-name",
    "layer",
    "colour",
    "font-override",
    "karaoke",
    "drawing",
    "fade",
    "textless-event",
    "embedded-section",
    "metadata",
    "region",
    "styling",
    "word-timestamp",
    "id-tag",
    "silence-marker",
    "untimed-line",
    "end-time",
    "joined-lines",
    "control-character",
];

pub fn caption_target_drops(target: OutputFormat) -> Option<Vec<&'static str>> {
    let kept: &[&str] = match target {
        OutputFormat::Lrc => &["control-character"],
        OutputFormat::Sbv | OutputFormat::PlainText => {
            &["end-time", "joined-lines", "control-character"]
        }
        OutputFormat::Ttml => &["italic", "bold", "underline", "end-time", "joined-lines"],
        OutputFormat::Srt | OutputFormat::MicroDvd => &[
            "italic",
            "bold",
            "underline",
            "end-time",
            "joined-lines",
            "control-character",
        ],
        OutputFormat::Vtt | OutputFormat::Ass | OutputFormat::Ssa => &[
            "italic",
            "bold",
            "underline",
            "comment",
            "end-time",
            "joined-lines",
            "control-character",
        ],
        _ => return None,
    };
    Some(
        CAPTION_CONSTRUCTS
            .into_iter()
            .filter(|construct| !kept.contains(construct))
            .collect(),
    )
}

crate::matrix::matrix_row!(SRT_ROW, [Srt], [PlainText: Stable, Vtt: Stable, Ass: Stable, Ssa: Stable, Lrc: Stable, Ttml: Stable, Sbv: Stable, MicroDvd: Stable]);

crate::matrix::matrix_row!(VTT_ROW, [Vtt], [PlainText: Stable, Srt: Stable, Ass: Stable, Ssa: Stable, Lrc: Stable, Ttml: Stable, Sbv: Stable, MicroDvd: Stable]);

crate::matrix::matrix_row!(
    ASS_ROW,
    [Ass],
    [PlainText: Stable, Srt: Stable, Vtt: Stable, Ass: Stable, Ssa: Stable, Ttml: Stable, Sbv: Stable, MicroDvd: Stable]
);

crate::matrix::matrix_row!(
    SSA_ROW,
    [Ssa],
    [PlainText: Stable, Srt: Stable, Vtt: Stable, Ass: Stable, Ssa: Stable, Ttml: Stable, Sbv: Stable, MicroDvd: Stable]
);

crate::matrix::matrix_row!(LRC_ROW, [Lrc], [PlainText: Stable, Srt: Stable, Vtt: Stable]);

crate::matrix::matrix_row!(TTML_ROW, [Ttml], [PlainText: Stable, Srt: Stable, Vtt: Stable, Ass: Stable, Ssa: Stable, Sbv: Stable, MicroDvd: Stable]);

crate::matrix::matrix_row!(SBV_ROW, [Sbv], [PlainText: Stable, Srt: Stable, Vtt: Stable, Ass: Stable, Ssa: Stable, Ttml: Stable, MicroDvd: Stable]);

crate::matrix::matrix_row!(MICRODVD_ROW, [MicroDvd], [PlainText: Stable, Srt: Stable, Vtt: Stable, Ass: Stable, Ssa: Stable, Ttml: Stable, Sbv: Stable]);
