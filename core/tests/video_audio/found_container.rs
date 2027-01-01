use iqleb_core::{convert, ConvertOptions, NoteKind, OutputFormat};

use super::support::fixture;

pub(crate) fn found(source: &str, name: &str, to: OutputFormat) -> Vec<(String, Option<String>)> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    std::fs::copy(fixture(source), &input).unwrap();
    let output = dir.path().join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    report
        .notes
        .into_iter()
        .zip(report.note_details)
        .filter(|(_, detail)| detail.kind == NoteKind::VideoBrandFound)
        .map(|(note, detail)| (note, detail.key))
        .collect()
}

#[test]
fn another_container_than_the_name_says_is_named_when_the_sound_is_copied() {
    assert_eq!(
        found("mp4-h264-aac.mp4", "a.mkv", OutputFormat::M4a),
        [(
            "The file is named as MKV but holds MP4 data (brand 'isom'), so it was read as MP4."
                .to_owned(),
            Some("MP4".to_owned())
        )]
    );
}

#[test]
fn another_container_than_the_name_says_is_named_when_the_sound_is_decoded() {
    assert_eq!(
        found("webm-vp8-vorbis.webm", "a.mp4", OutputFormat::Wav),
        [(
            "The file is named as MP4 but holds WebM data, so it was read as WebM.".to_owned(),
            Some("WebM".to_owned())
        )]
    );
}

#[test]
fn a_video_under_its_own_name_gets_no_such_note_for_its_sound() {
    for (source, name, to) in [
        ("mp4-h264-aac.mp4", "a.mp4", OutputFormat::M4a),
        ("webm-vp8-vorbis.webm", "a.webm", OutputFormat::Wav),
        ("mkv-h264-flac.mkv", "a.mkv", OutputFormat::Flac),
    ] {
        assert!(found(source, name, to).is_empty(), "{source} as {name}");
    }
}
