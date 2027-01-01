use iqleb_core::subtitle::parse_ttml;

fn document(attributes: &str, begin: &str, end: &str) -> String {
    format!(
        "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" {attributes}><body><div><p begin=\"{begin}\" end=\"{end}\">a</p></div></body></tt>"
    )
}

const FILM: &str = "ttp:frameRate=\"24\" ttp:frameRateMultiplier=\"1000 1001\"";
const NTSC: &str = "ttp:frameRate=\"30\" ttp:frameRateMultiplier=\"1000 1001\"";

fn one_cue(attributes: &str, begin: &str, end: &str) -> (u64, u64) {
    let cues = parse_ttml(&document(attributes, begin, end)).unwrap().cues;
    (cues[0].start, cues[0].end)
}

#[test]
fn non_drop_smpte_times_go_through_their_frame_count() {
    for mode in ["", "ttp:dropMode=\"nonDrop\""] {
        assert_eq!(
            one_cue(
                &format!("ttp:timeBase=\"smpte\" {mode} {FILM}"),
                "01:00:00:00",
                "01:00:01:06"
            ),
            (3_603_600, 3_604_851)
        );
    }
    assert_eq!(
        one_cue(
            &format!("ttp:timeBase=\"smpte\" {FILM}"),
            "01:00:00",
            "01:00:00.25"
        ),
        (3_603_600, 3_603_850)
    );
}

#[test]
fn drop_frame_smpte_times_leave_out_the_dropped_labels() {
    let ntsc = format!("ttp:timeBase=\"smpte\" ttp:dropMode=\"dropNTSC\" {NTSC}");
    assert_eq!(
        one_cue(&ntsc, "00:00:59:29", "00:01:00:02"),
        (60_027, 60_060)
    );
    assert_eq!(
        one_cue(&ntsc, "00:10:00:00", "01:00:00:00"),
        (599_999, 3_599_996)
    );
    let pal = format!("ttp:timeBase=\"smpte\" ttp:dropMode=\"dropPAL\" {NTSC}");
    assert_eq!(
        one_cue(&pal, "00:01:59:29", "00:02:00:04"),
        (120_087, 120_120)
    );
    assert_eq!(
        one_cue(&pal, "00:20:00:00", "01:00:00:00"),
        (1_199_999, 3_599_996)
    );
}

#[test]
fn an_unknown_drop_mode_is_refused_by_name() {
    let error = parse_ttml(&document(
        "ttp:timeBase=\"smpte\" ttp:dropMode=\"drop\"",
        "1s",
        "2s",
    ))
    .unwrap_err()
    .to_string();
    assert!(error.contains("dropMode 'drop'"), "{error}");
}

#[test]
fn media_and_whole_rate_times_keep_the_clock_value() {
    for base in ["", "ttp:timeBase=\"media\" ttp:dropMode=\"nonDrop\""] {
        assert_eq!(
            one_cue(&format!("{base} {FILM}"), "01:00:00:00", "01:00:01:06"),
            (3_600_000, 3_601_250)
        );
    }
    for rate in ["ttp:frameRate=\"25\"", ""] {
        assert_eq!(
            one_cue(
                &format!("ttp:timeBase=\"smpte\" {rate}"),
                "01:00:00",
                "01:00:01.500"
            ),
            (3_600_000, 3_601_500)
        );
    }
}

#[test]
fn a_frame_label_without_a_rate_counts_thirty_frames_a_second() {
    assert_eq!(
        one_cue("ttp:timeBase=\"smpte\"", "00:00:01:15", "00:00:02:00"),
        (1_500, 2_000)
    );
    assert!(parse_ttml(&document("", "00:00:01:15", "00:00:02:00")).is_err());
}

#[test]
fn an_unusable_rate_is_refused_instead_of_read_as_elapsed_time() {
    for rate in [
        "ttp:frameRate=\"24\" ttp:frameRateMultiplier=\"1000/1001\"",
        "ttp:frameRate=\"0\"",
        "ttp:frameRate=\"abc\"",
    ] {
        let attributes = format!("ttp:timeBase=\"smpte\" {rate}");
        let error = parse_ttml(&document(&attributes, "01:00:00", "01:00:01"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("frameRate"), "{error}");
    }
}
