use std::path::Path;

use iqleb_core::video::{
    describe, open_demuxer, Container, ContainerInfo, Demuxer, MuxerCaps, PlanDescription,
    StreamKind, VideoLimits, VideoOptions, VideoSelection,
};
use iqleb_core::ConversionCancellation;

use super::support::*;

const MULTI_TRACK: &str = "mkv-h264-two-aac-subtitle.mkv";

fn options(video_stream: Option<usize>, audio_stream: Option<usize>) -> VideoOptions {
    VideoOptions {
        selection: VideoSelection {
            video_stream,
            audio_stream,
        },
        ..VideoOptions::default()
    }
}

fn remux_selecting(input: &Path, target: Container, options: &VideoOptions) -> Remuxed {
    remux_with(
        input,
        target,
        &VideoLimits::default(),
        options,
        &ConversionCancellation::new(),
    )
}

fn source(name: &str) -> ContainerInfo {
    open_demuxer(&fixture(name), &VideoLimits::default())
        .unwrap()
        .info()
        .clone()
}

fn audio_indices(info: &ContainerInfo) -> Vec<usize> {
    info.streams
        .iter()
        .enumerate()
        .filter(|(_, stream)| stream.kind() == StreamKind::Audio)
        .map(|(index, _)| index)
        .collect()
}

#[test]
fn the_default_copies_the_first_audio_stream_and_lists_the_rest() {
    let input = fixture(MULTI_TRACK);
    let info = source(MULTI_TRACK);
    let remuxed = remux_selecting(&input, Container::Mkv, &options(None, None));
    let report = remuxed.result.unwrap();

    assert_eq!(report.dropped.audio, audio_indices(&info).len() - 1);
    let note = report.notes[0].sentence();
    let second = audio_indices(&info)[1];
    assert!(note.contains(&format!("stream {second} audio")), "{note}");
}

#[test]
fn an_audio_stream_flag_copies_that_stream_and_lists_the_one_left_out() {
    let input = fixture(MULTI_TRACK);
    let info = source(MULTI_TRACK);
    let (first, second) = (audio_indices(&info)[0], audio_indices(&info)[1]);
    let remuxed = remux_selecting(&input, Container::Mkv, &options(None, Some(second)));
    let report = remuxed.result.unwrap();

    let (output, packets) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
    let out_audio = first_of(&output, StreamKind::Audio).unwrap();
    assert_eq!(output.streams[out_audio].codec, info.streams[second].codec);
    assert_eq!(
        output.streams[out_audio].detail,
        info.streams[second].detail
    );
    let (_, source_packets) = read_all(&input, &VideoLimits::default()).unwrap();
    assert_eq!(
        packets.iter().filter(|p| p.stream == out_audio).count(),
        source_packets.iter().filter(|p| p.stream == second).count()
    );
    let note = report.notes[0].sentence();
    assert!(note.contains(&format!("stream {first} audio")), "{note}");
    assert!(!note.contains(&format!("stream {second} audio")), "{note}");
}

#[test]
fn a_video_stream_flag_naming_the_default_changes_nothing() {
    let input = fixture(MULTI_TRACK);
    let info = source(MULTI_TRACK);
    let video = first_of(&info, StreamKind::Video).unwrap();
    let chosen = remux_selecting(&input, Container::Mkv, &options(Some(video), None));
    let plain = remux_selecting(&input, Container::Mkv, &options(None, None));

    assert_eq!(
        std::fs::read(&chosen.output).unwrap(),
        std::fs::read(&plain.output).unwrap()
    );
}

#[test]
fn an_index_past_the_last_stream_refuses_and_writes_nothing() {
    let input = fixture(MULTI_TRACK);
    let count = source(MULTI_TRACK).streams.len();
    for flags in [options(Some(count), None), options(None, Some(count))] {
        let remuxed = remux_selecting(&input, Container::Mkv, &flags);
        let error = remuxed.result.unwrap_err();

        assert_eq!(error.kind(), "video-stream-not-found");
        assert!(error
            .to_string()
            .contains(&format!("has no stream {count}")));
        assert!(!remuxed.output.exists());
    }
}

#[test]
fn a_stream_of_the_wrong_kind_refuses() {
    let input = fixture(MULTI_TRACK);
    let info = source(MULTI_TRACK);
    let audio = audio_indices(&info)[0];
    let video = first_of(&info, StreamKind::Video).unwrap();
    let subtitle = first_of(&info, StreamKind::Subtitle).unwrap();
    for flags in [
        options(Some(audio), None),
        options(None, Some(video)),
        options(None, Some(subtitle)),
    ] {
        let remuxed = remux_selecting(&input, Container::Mkv, &flags);
        let error = remuxed.result.unwrap_err();

        assert_eq!(error.kind(), "video-stream-kind-mismatch");
        assert!(!remuxed.output.exists());
    }
}

#[test]
fn the_plan_line_matches_the_operation_on_every_fixture_route() {
    for name in FIXTURES {
        let input = fixture(name);
        let info = source(name);
        for target in TARGETS {
            let flags = options(None, None);
            let description = describe(
                &input,
                Path::new("out"),
                &info,
                &MuxerCaps::for_container(target),
                &flags,
            );
            let remuxed = remux_selecting(&input, target, &flags);
            match (description, remuxed.result) {
                (PlanDescription::Refuse(refusal), Err(error)) => {
                    assert_eq!(refusal.kind(), error.kind(), "{name} -> {target:?}");
                }
                (
                    PlanDescription::Remux {
                        kept,
                        left_out,
                        dropped,
                        ..
                    },
                    Ok(report),
                ) => {
                    let (output, _) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
                    let planned: Vec<_> = kept.iter().map(|s| (s.kind, s.codec.clone())).collect();
                    let written: Vec<_> = output
                        .streams
                        .iter()
                        .map(|s| (s.kind(), s.codec.name().to_string()))
                        .collect();
                    assert_eq!(planned, written, "{name} -> {target:?}");
                    assert_eq!(
                        kept.iter().map(|s| s.kind).collect::<Vec<_>>(),
                        report.copied_streams,
                        "{name} -> {target:?}"
                    );
                    assert_eq!(dropped, report.dropped, "{name} -> {target:?}");
                    assert_eq!(left_out.len(), dropped.total(), "{name} -> {target:?}");
                }
                (description, result) => {
                    panic!("{name} -> {target:?}: {description} vs {result:?}")
                }
            }
        }
    }
}

#[test]
fn an_explicit_selection_names_the_source_stream_in_the_plan_line() {
    let info = source(MULTI_TRACK);
    let second = audio_indices(&info)[1];
    let description = describe(
        Path::new("in"),
        Path::new("out"),
        &info,
        &MuxerCaps::for_container(Container::Mkv),
        &options(None, Some(second)),
    );

    assert!(
        description
            .to_string()
            .contains(&format!("copy audio stream {second} ")),
        "{description}"
    );
}

#[test]
fn a_plan_that_selects_nothing_keeps_the_established_wording() {
    let info = source(MULTI_TRACK);
    let line = describe(
        Path::new("in"),
        Path::new("out"),
        &info,
        &MuxerCaps::for_container(Container::Mkv),
        &options(None, None),
    )
    .to_string();

    assert!(
        line.starts_with("Remux to MKV (beta): copy video "),
        "{line}"
    );
    assert!(!line.contains("stream 0"), "{line}");
}
