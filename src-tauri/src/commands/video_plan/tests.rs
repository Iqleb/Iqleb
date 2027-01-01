use std::path::PathBuf;

use super::*;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/video/mkv-h264-two-aac-subtitle.mkv")
}

fn indices(streams: &[PlannedStream]) -> Vec<usize> {
    streams.iter().map(|stream| stream.index).collect()
}

fn refusal(plan: &VideoPlan) -> Option<&str> {
    Some(plan.refusal.as_ref()?.fields["refusal"].as_str())
}

fn args(json: &str) -> VideoArgs {
    serde_json::from_str(json).unwrap()
}

#[test]
fn the_default_plan_copies_the_first_of_each_and_lists_the_rest() {
    let plan = plan(&fixture(), Container::Mp4, VideoArgs::default(), false).unwrap();

    assert_eq!(plan.outcome, "remux");
    assert_eq!(plan.target, "MP4");
    assert_eq!(plan.tier, Some("beta"));
    assert_eq!(indices(&plan.copies), [0, 1]);
    assert_eq!(indices(&plan.left_out), [2, 3]);
}

#[test]
fn a_selected_audio_stream_replaces_the_default() {
    let plan = plan(
        &fixture(),
        Container::Mkv,
        args(r#"{"audioStream":2}"#),
        false,
    )
    .unwrap();

    assert_eq!(indices(&plan.copies), [0, 2]);
    assert_eq!(indices(&plan.left_out), [1, 3]);
}

#[test]
fn a_container_that_cannot_carry_the_codec_is_a_refusal_with_the_engine_message() {
    let plan = plan(&fixture(), Container::WebM, VideoArgs::default(), false).unwrap();

    assert_eq!(plan.outcome, "refuse");
    assert_eq!(refusal(&plan), Some("video-codec-not-carried"));
    assert!(plan.copies.is_empty());
    assert!(plan
        .refusal
        .unwrap()
        .message
        .contains("WebM cannot carry H.264"));
}

#[test]
fn an_index_that_does_not_exist_is_a_refusal() {
    let plan = plan(
        &fixture(),
        Container::Mp4,
        args(r#"{"videoStream":9}"#),
        false,
    )
    .unwrap();

    assert_eq!(refusal(&plan), Some("video-stream-not-found"));
}

#[test]
fn the_plan_counts_the_tags_that_the_metadata_setting_keeps() {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/video/mp4-h264-aac.mp4");
    let mut bytes = std::fs::read(source).unwrap();
    let tag = bytes
        .windows(4)
        .position(|name| name == b"\xa9too")
        .unwrap();
    bytes[tag..tag + 4].copy_from_slice(b"\xa9mak");
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("phone.mp4");
    std::fs::write(&input, &bytes).unwrap();
    let tags = |strip| {
        plan(&input, Container::Mov, VideoArgs::default(), strip)
            .unwrap()
            .metadata
    };

    assert_eq!((tags(false), tags(true)), (1, 0));
}

fn sound(name: &str, to: OutputFormat, audio: &str) -> VideoPlan {
    let input = fixture().with_file_name(name);
    let audio: AudioArgs = serde_json::from_str(audio).unwrap();
    let options = sound_options(
        to,
        VideoArgs::default(),
        audio.into_options().unwrap(),
        true,
    );
    plan_sound(&input, &options).unwrap()
}

#[test]
fn a_film_without_sound_is_refused_for_an_audio_target() {
    let plan = sound("mkv-vp9-rgb.mkv", OutputFormat::Wav, "{}");

    assert_eq!(plan.outcome, "refuse");
    assert_eq!(refusal(&plan), Some("video-no-audio-stream"));
}

#[test]
fn sound_that_can_only_be_copied_is_refused_once_a_setting_would_change_it() {
    let copied = sound("mp4-h264-aac.mp4", OutputFormat::M4a, "{}");
    let changed = sound(
        "mp4-h264-aac.mp4",
        OutputFormat::M4a,
        r#"{"sampleRate":22050}"#,
    );

    assert_eq!((copied.outcome, refusal(&copied)), ("convert", None));
    assert_eq!(refusal(&changed), Some("video-audio-reencode-unavailable"));
}

#[test]
fn non_m4a_aac_and_undecodable_sound_report_distinct_refusals() {
    let aac_wav = sound("mp4-h264-aac.mp4", OutputFormat::Wav, "{}");
    let opus_wav = sound("mp4-h264-opus.mp4", OutputFormat::Wav, "{}");

    assert_eq!(refusal(&aac_wav), Some("video-codec-not-carried"));
    assert_eq!(refusal(&opus_wav), Some("video-audio-codec-unavailable"));
}

#[test]
fn a_channel_count_the_sound_cannot_be_mixed_to_is_refused() {
    let plan = sound("mkv-h264-flac.mkv", OutputFormat::Wav, r#"{"channels":3}"#);

    assert_eq!(plan.outcome, "refuse");
    assert_eq!(refusal(&plan), Some("audio-target-channels"));
    let fields = &plan.refusal.as_ref().unwrap().fields;
    assert_eq!(fields["output"], "mkv-h264-flac.wav");
    assert_eq!((&*fields["from"], &*fields["to"]), ("1", "3"));
}
