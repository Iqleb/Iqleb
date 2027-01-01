use iqleb_core::subtitle::{parse_sbv, parse_srt, write_sbv, CaptionError};

use super::support::{fixture_text, text, timed};

#[test]
fn youtube_export_reads_exact_times_and_unmarked_text() {
    let captions = parse_sbv(&fixture_text("youtube.sbv")).unwrap();
    assert_eq!(
        timed(&captions),
        [
            (1000, 2500, "Hello, world.".to_owned()),
            (
                3000,
                4500,
                "Tom & Jerry say 1 < 2\nand <b>no markup</b> here".to_owned()
            ),
            (5000, 6000, "مرحبا بالعالم".to_owned()),
            (60250, 61000, "שלום עולם".to_owned()),
        ]
    );
    assert!(captions.constructs().is_empty());
}

#[test]
fn writing_sbv_round_trips_and_drops_markup() {
    let captions = parse_srt(&fixture_text("basic.srt")).unwrap();
    let written = write_sbv(&captions).unwrap();
    assert!(written.starts_with("0:00:01.000,0:00:02.500\nHello, world.\n\n"));
    assert!(written.contains("and bold under\n"));
    let back = parse_sbv(&written).unwrap();
    assert_eq!(back.cues.len(), captions.cues.len());
    assert_eq!(
        parse_sbv(&write_sbv(&back).unwrap()).unwrap().cues,
        back.cues
    );
}

#[test]
fn a_block_without_a_readable_timing_line_names_its_line() {
    assert!(matches!(
        parse_sbv("0:00:01.000,0:00:02.000\nok\n\nnot timing\ntext\n").unwrap_err(),
        CaptionError::BadTiming { line: 4, .. }
    ));
}

#[test]
fn an_sbv_timing_line_starts_a_new_cue_without_a_blank_line_before_it() {
    for ending in ["\n", "\r\n", "\r"] {
        let source = "0:00:01.000,0:00:02.000\nHello\n1984\n0:00:03.000,0:00:04.000\n0:00:05.000 , 0:00:06.000\nWorld\n"
            .replace('\n', ending);
        let captions = parse_sbv(&source).unwrap();
        assert_eq!(
            timed(&captions),
            [
                (1_000, 2_000, "Hello\n1984".to_owned()),
                (3_000, 4_000, String::new()),
                (5_000, 6_000, "World".to_owned()),
            ],
            "{source:?}"
        );
    }
}

#[test]
fn sbv_text_that_is_not_a_full_timing_line_stays_text() {
    for line in [
        "10,20",
        "0:00:03.000",
        "0:00:03.000,",
        "0:00:03.000,0:00:04",
        "0:00:03.000,0:00:04.000 is a timing line",
        "at 0:00:03.000,0:00:04.000",
    ] {
        let source = format!("0:00:01.000,0:00:02.000\nHello\n{line}\nWorld\n");
        let captions = parse_sbv(&source).unwrap();
        assert_eq!(captions.cues.len(), 1, "{line}");
        assert_eq!(
            text(&captions.cues[0].spans),
            format!("Hello\n{line}\nWorld")
        );
    }
}

#[test]
fn an_sbv_block_that_starts_with_text_is_refused_also_when_a_timing_line_follows() {
    assert!(matches!(
        parse_sbv("not timing\n0:00:03.000,0:00:04.000\nWorld\n").unwrap_err(),
        CaptionError::BadTiming { line: 1, .. }
    ));
}
