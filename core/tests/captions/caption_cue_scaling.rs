use iqleb_core::subtitle::{parse_microdvd, parse_sbv, parse_ttml, CaptionError, MAX_CUES};

fn sbv(count: usize) -> String {
    "0:00:01.000,0:00:02.000\nA\n\n".repeat(count)
}

fn microdvd(count: usize) -> String {
    "{1}{25}A\n".repeat(count)
}

fn ttml(count: usize) -> String {
    format!(
        "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div>{}</div></body></tt>",
        "<p begin=\"1s\" end=\"2s\">A</p>".repeat(count)
    )
}

fn too_many() -> CaptionError {
    CaptionError::TooManyCues { limit: MAX_CUES }
}

#[test]
fn sbv_cues_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    assert_eq!(parse_sbv(&sbv(MAX_CUES)).unwrap().cues.len(), MAX_CUES);
    for count in [MAX_CUES + 1, 8 * MAX_CUES] {
        assert_eq!(parse_sbv(&sbv(count)).unwrap_err(), too_many(), "{count}");
    }
}

#[test]
fn microdvd_cues_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    let rate = Some(25.0);
    assert_eq!(
        parse_microdvd(&microdvd(MAX_CUES), rate)
            .unwrap()
            .cues
            .len(),
        MAX_CUES
    );
    for count in [MAX_CUES + 1, 8 * MAX_CUES] {
        assert_eq!(
            parse_microdvd(&microdvd(count), rate).unwrap_err(),
            too_many(),
            "{count}"
        );
    }
}

#[test]
fn ttml_cues_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    assert_eq!(parse_ttml(&ttml(MAX_CUES)).unwrap().cues.len(), MAX_CUES);
    for count in [MAX_CUES + 1, 8 * MAX_CUES] {
        assert_eq!(parse_ttml(&ttml(count)).unwrap_err(), too_many(), "{count}");
    }
}
