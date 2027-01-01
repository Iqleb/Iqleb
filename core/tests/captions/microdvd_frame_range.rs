use iqleb_core::subtitle::{parse_microdvd, parse_vtt, write_microdvd};

fn written(end: &str) -> Result<String, String> {
    let captions = parse_vtt(&format!(
        "WEBVTT\n\n00:01.000 --> 00:02.000\na\n\n00:03.000 --> {end}\nb\n"
    ))
    .unwrap();
    write_microdvd(&captions, Some(1000.0)).map_err(|error| error.to_string())
}

#[test]
fn a_time_beyond_the_highest_frame_number_is_refused_with_its_cue() {
    assert_eq!(
        written("2777:46:40.000").unwrap_err(),
        "cue 2 reaches 2777:46:40.000, beyond frame 9999999999, the highest MicroDVD frame number Iqleb reads"
    );
}

#[test]
fn the_highest_frame_number_is_written_and_read_back() {
    let text = written("2777:46:39.999").unwrap();

    assert!(text.contains("{3000}{9999999999}b"), "{text}");
    assert_eq!(
        parse_microdvd(&text, None).unwrap().cues[1].end,
        9_999_999_999
    );
}
