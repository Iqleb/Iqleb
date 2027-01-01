use crate::common::dirs::names;
use crate::common::options::options_for;
use iqleb_core::subtitle::{
    parse_srt, parse_vtt, read_captions, CaptionError, MAX_CAPTION_INPUT_BYTES, MAX_CUES,
};
use iqleb_core::IqlebError;

#[test]
fn more_cues_than_the_limit_are_refused() {
    let cue = "00:00:01,000 --> 00:00:02,000\nA\n\n";
    let text = cue.repeat(MAX_CUES + 1);
    assert_eq!(
        parse_srt(&text).unwrap_err(),
        CaptionError::TooManyCues { limit: MAX_CUES }
    );
    assert_eq!(
        parse_srt(&cue.repeat(MAX_CUES)).unwrap().cues.len(),
        MAX_CUES
    );
}

#[test]
fn eight_times_the_cue_limit_stops_at_the_limit_before_reading_further() {
    let cue = "00:00:01,000 --> 00:00:02,000\nA\n\n";
    let mut text = cue.repeat(MAX_CUES + 1);
    text.push_str("not a timing line\nB\n\n");
    text.push_str(&cue.repeat(7 * MAX_CUES));
    assert_eq!(
        parse_srt(&text).unwrap_err(),
        CaptionError::TooManyCues { limit: MAX_CUES }
    );
    let vtt_cue = "00:00:01.000 --> 00:00:02.000\nA\n\n";
    let mut vtt = String::from("WEBVTT\n\n");
    vtt.push_str(&vtt_cue.repeat(MAX_CUES + 1));
    vtt.push_str("00:00 --> 00:01\nB\n\n");
    vtt.push_str(&vtt_cue.repeat(7 * MAX_CUES));
    assert_eq!(
        parse_vtt(&vtt).unwrap_err(),
        CaptionError::TooManyCues { limit: MAX_CUES }
    );
    assert_eq!(
        parse_vtt(&format!("WEBVTT\n\n{}", vtt_cue.repeat(MAX_CUES)))
            .unwrap()
            .cues
            .len(),
        MAX_CUES
    );
}

#[test]
fn eight_times_the_size_limit_is_refused_after_reading_only_the_limit() {
    use std::io::{Seek, SeekFrom, Write};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.srt");
    let limit = MAX_CAPTION_INPUT_BYTES;
    let mut file = std::fs::File::create(&path).unwrap();
    file.write_all(&vec![b'a'; limit as usize + 16]).unwrap();
    file.seek(SeekFrom::Start(2 * limit)).unwrap();
    file.write_all(&[0xFF]).unwrap();
    file.set_len(8 * limit).unwrap();
    drop(file);
    let error = read_captions(&path, "SRT captions", None).unwrap_err();
    assert!(matches!(error, IqlebError::InvalidData { .. }), "{error:?}");
    assert!(error.to_string().contains("larger than 32 MiB"), "{error}");
}

#[test]
fn a_decoded_size_over_the_limit_is_refused_for_a_wide_encoding_too() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.srt");
    let limit = MAX_CAPTION_INPUT_BYTES as usize;
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(std::iter::repeat_n([b'a', 0], limit + 1).flatten());
    std::fs::write(&path, bytes).unwrap();
    let error = read_captions(&path, "SRT captions", None).unwrap_err();
    assert!(error.to_string().contains("larger than 32 MiB"), "{error}");
}

#[test]
fn a_cancelled_conversion_keeps_the_destination_and_leaves_no_temporary() {
    use iqleb_core::{convert_with_cancellation, ConversionCancellation, OutputFormat};

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.srt");
    std::fs::write(&input, "1\n00:00:01,000 --> 00:00:02,000\nA\n").unwrap();
    let output = dir.path().join("a.vtt");
    std::fs::write(&output, "kept").unwrap();
    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();
    let options = options_for(OutputFormat::Vtt);
    let error = convert_with_cancellation(&input, &output, &options, &cancellation, move |_| {
        from_callback.cancel()
    })
    .unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "kept");
    assert_eq!(names(dir.path()), ["a.srt", "a.vtt"]);
}

#[test]
fn a_file_one_byte_over_the_size_limit_is_refused_and_one_at_it_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.srt");
    let limit = MAX_CAPTION_INPUT_BYTES as usize;
    std::fs::write(&path, vec![b'a'; limit]).unwrap();
    assert_eq!(
        read_captions(&path, "SRT captions", None)
            .unwrap()
            .text
            .len(),
        limit
    );
    std::fs::write(&path, vec![b'a'; limit + 1]).unwrap();
    let error = read_captions(&path, "SRT captions", None).unwrap_err();
    assert!(matches!(error, IqlebError::InvalidData { .. }), "{error:?}");
    assert!(error.to_string().contains("larger than 32 MiB"), "{error}");
}

#[cfg(unix)]
#[test]
fn an_output_path_that_resolves_to_the_input_is_refused() {
    use iqleb_core::{convert, OutputFormat};

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.srt");
    let original = "1\n00:00:01,000 --> 00:00:02,000\nA\n";
    std::fs::write(&input, original).unwrap();
    let output = dir.path().join("a.vtt");
    std::os::unix::fs::symlink(&input, &output).unwrap();
    let options = options_for(OutputFormat::Vtt);
    let error = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(
        matches!(error, IqlebError::OutputIsInput { .. }),
        "{error:?}"
    );
    assert_eq!(std::fs::read_to_string(&input).unwrap(), original);
}
