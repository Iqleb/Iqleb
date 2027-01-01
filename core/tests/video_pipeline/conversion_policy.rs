use std::path::Path;

use iqleb_core::video::{
    describe, Chapter, Codec, Container, ContainerInfo, MuxerCaps, PlanDescription, StreamDetail,
    VideoNote, VideoOptions,
};

use super::support::*;

fn caps(container: Container) -> MuxerCaps {
    MuxerCaps::for_container(container)
}

fn plan_text(info: &iqleb_core::video::ContainerInfo, container: Container) -> PlanDescription {
    describe(
        Path::new("in"),
        Path::new("out"),
        info,
        &caps(container),
        &VideoOptions::default(),
    )
}

#[test]
fn a_target_that_carries_every_stream_remuxes() {
    let description = plan_text(&standard_info(), Container::Mkv);

    assert_eq!(
        description.to_string(),
        "Remux to MKV (beta): copy video H.264 (1920x1080, 30 fps), copy audio AAC (48,000 Hz, 2 channels)."
    );
}

#[test]
fn the_description_names_what_is_left_out_and_carried() {
    let mut info = info(
        TEST_CONTAINER,
        vec![
            video_stream(Codec::Vp9),
            audio_stream(Codec::Opus),
            audio_stream(Codec::Opus),
            other_stream(StreamDetail::Subtitle),
        ],
    );
    info.chapters = vec![iqleb_core::video::Chapter {
        start_micros: 0,
        end_micros: 1,
        title: None,
    }];
    info.metadata = vec![("a".into(), "b".into()), ("c".into(), "d".into())];

    assert_eq!(
        plan_text(&info, Container::WebM).to_string(),
        "Remux to WebM (beta): copy video VP9 (1920x1080, 30 fps), copy audio Opus (48,000 Hz, 2 channels); leave out 1 audio stream, 1 subtitle stream; carry 1 chapters and 2 metadata fields."
    );
}

#[test]
fn a_variable_frame_rate_is_described_as_variable() {
    let mut video = video_stream(Codec::H264);
    if let StreamDetail::Video(params) = &mut video.detail {
        params.frame_rate = iqleb_core::video::FrameRate::Variable { average: None };
    }
    let text = plan_text(&info(TEST_CONTAINER, vec![video]), Container::Mp4).to_string();

    assert!(text.contains("(1920x1080, variable frame rate)"), "{text}");
}

#[test]
fn a_target_that_cannot_carry_the_codec_refuses_and_never_transcodes() {
    let info = info(
        TEST_CONTAINER,
        vec![video_stream(Codec::H264), audio_stream(Codec::Opus)],
    );
    let description = plan_text(&info, Container::WebM);

    assert_eq!(
        description.to_string(),
        "Refuse: Cannot write 'out': WebM cannot carry H.264 streams, and Iqleb copies packets without re-encoding them. Choose a container that carries H.264."
    );
}

#[test]
fn an_audio_codec_the_target_cannot_carry_is_refused_too() {
    let info = info(
        TEST_CONTAINER,
        vec![video_stream(Codec::H264), audio_stream(Codec::Vorbis)],
    );
    let text = plan_text(&info, Container::Mp4).to_string();

    assert!(text.contains("MP4 cannot carry Vorbis streams"), "{text}");
}

#[test]
fn a_codec_no_container_knows_is_refused_by_name() {
    let info = info(
        TEST_CONTAINER,
        vec![video_stream(Codec::Other("VC-1".to_string()))],
    );
    for container in [
        Container::Mp4,
        Container::Mov,
        Container::Mkv,
        Container::WebM,
    ] {
        let text = plan_text(&info, container).to_string();
        assert!(text.contains("cannot carry VC-1 streams"), "{text}");
    }
}

#[test]
fn a_file_without_a_video_stream_is_refused() {
    let info = info(TEST_CONTAINER, vec![audio_stream(Codec::Aac)]);
    let converted = convert(&info, &audio_packets(0, 30), &Run::default());

    assert_eq!(refusal_kind(&converted.result), "video-no-video-stream");
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "'{}' holds no video stream. Iqleb's video conversion copies the first video stream.",
            converted.dir.path().join("in.tv").display()
        )
    );
}

#[test]
fn every_unsupported_container_is_refused_on_read_with_its_reason() {
    let reasons = [
        ("avi", "AVI", "no qualifying demuxer exists"),
        (
            "asf",
            "ASF or WMV",
            "Microsoft's ASF and WMV formats are proprietary and no qualifying engine exists",
        ),
        (
            "wmv",
            "ASF or WMV",
            "Microsoft's ASF and WMV formats are proprietary and no qualifying engine exists",
        ),
        (
            "flv",
            "FLV",
            "its specification licence has not been confirmed",
        ),
        (
            "ogv",
            "OGV",
            "it needs Theora video, and no engine qualifies",
        ),
    ];
    for (name, label, reason) in reasons {
        let info = info(
            name,
            vec![video_stream(Codec::H264), audio_stream(Codec::Aac)],
        );
        let converted = convert(&info, &standard_packets(6, false), &Run::default());

        assert_eq!(
            refusal_kind(&converted.result),
            "video-container-unsupported"
        );
        assert_eq!(
            refusal_text(&converted.result),
            format!(
                "'{}' is in the {label} format, and Iqleb does not convert it: {reason}.",
                converted.dir.path().join("in.tv").display()
            ),
            "{name}"
        );
        assert!(!converted.output.exists());
    }
}

fn assert_refused_on_write(container: Container, reason: &str) {
    let muxer = TestMuxer::with_caps(full_caps(container.name()));
    let converted = convert_with(
        &standard_info(),
        &standard_packets(6, false),
        &[],
        &Run::default(),
        muxer,
    );

    assert_eq!(
        refusal_kind(&converted.result),
        "video-container-unsupported"
    );
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "Cannot write '{}': Iqleb does not write the {} format: {}.",
            converted.dir.path().join("out.tv").display(),
            container.label(),
            reason
        )
    );
    assert!(converted.muxer.begun.is_none());
}

#[test]
fn every_unsupported_container_is_refused_on_write_with_its_reason() {
    for container in Container::ALL.into_iter().filter(|c| c.tier().is_none()) {
        assert_refused_on_write(container, container.reason_unsupported());
    }
}

#[test]
fn an_input_only_container_is_refused_on_write_with_its_reason() {
    for container in [Container::MpegTs, Container::MpegPs] {
        assert!(container.reads() && !container.writes());
        assert_refused_on_write(container, "it is offered as an input only");
    }
}

#[test]
fn a_target_without_chapter_or_metadata_slots_drops_them_with_notes() {
    let mut info = standard_info();
    info.chapters = vec![iqleb_core::video::Chapter {
        start_micros: 0,
        end_micros: 10,
        title: None,
    }];
    info.metadata = vec![("a".into(), "b".into()), ("c".into(), "d".into())];
    let muxer = TestMuxer::with_caps(MuxerCaps {
        chapters: false,
        metadata: false,
        ..full_caps(TEST_CONTAINER)
    });
    let converted = convert_with(
        &info,
        &standard_packets(6, false),
        &[],
        &Run::default(),
        muxer,
    );
    let report = converted.result.unwrap();

    let sentences: Vec<_> = report
        .notes
        .iter()
        .map(|n| (n.code(), n.sentence()))
        .collect();
    assert_eq!(
        sentences,
        vec![
            (
                "video-chapters-dropped",
                "1 chapter cannot be stored in TESTCONTAINER and was left out.".to_string()
            ),
            (
                "video-metadata-dropped",
                "2 metadata fields cannot be stored in TESTCONTAINER and were left out."
                    .to_string()
            ),
        ]
    );
    let begun = converted.muxer.begun.unwrap();
    assert!(begun.chapters.is_empty() && begun.metadata.is_empty());
}

fn with_chapters(count: u64) -> ContainerInfo {
    let mut info = standard_info();
    info.chapters = (0..count)
        .map(|start| Chapter {
            start_micros: start,
            end_micros: start + 1,
            title: None,
        })
        .collect();
    info
}

fn convert_chapters(count: u64, caps: MuxerCaps, fail_on_loss: bool) -> Converted {
    let run = Run {
        options: VideoOptions {
            fail_on_loss,
            ..VideoOptions::default()
        },
        ..Run::default()
    };
    convert_with(
        &with_chapters(count),
        &standard_packets(6, false),
        &[],
        &run,
        TestMuxer::with_caps(caps),
    )
}

#[test]
fn chapters_after_the_255th_are_reported_for_the_mp4_family() {
    for container in [
        Container::Mp4,
        Container::Mov,
        Container::ThreeGp,
        Container::ThreeG2,
        Container::M4v,
    ] {
        let converted = convert_chapters(300, caps(container), false);
        assert_eq!(
            converted.result.unwrap().notes,
            [VideoNote::ChaptersDropped {
                count: 45,
                container: container.label().to_string()
            }]
        );
        assert_eq!(
            converted.muxer.begun.unwrap().chapters,
            with_chapters(255).chapters
        );

        let refused = convert_chapters(300, caps(container), true);
        assert_eq!(refusal_kind(&refused.result), "video-fidelity-loss");
        assert!(refusal_text(&refused.result).contains("(video-chapters-dropped)"));

        let converted = convert_chapters(255, caps(container), true);
        assert!(converted.result.unwrap().notes.is_empty());
        assert_eq!(converted.muxer.begun.unwrap().chapters.len(), 255);
    }
    let text = plan_text(&with_chapters(300), Container::Mp4).to_string();
    assert!(text.contains("carry 255 chapters"), "{text}");
}

#[test]
fn chapters_without_a_limit_are_all_kept_and_without_a_slot_all_reported() {
    let converted = convert_chapters(300, caps(Container::Mkv), true);
    assert!(converted.result.unwrap().notes.is_empty());
    assert_eq!(converted.muxer.begun.unwrap().chapters.len(), 300);

    let without_chapters = MuxerCaps {
        chapters: false,
        ..caps(Container::Mp4)
    };
    let converted = convert_chapters(300, without_chapters, false);
    assert_eq!(
        converted.result.unwrap().notes,
        [VideoNote::ChaptersDropped {
            count: 300,
            container: "MP4".to_string()
        }]
    );
    assert!(converted.muxer.begun.unwrap().chapters.is_empty());
}

#[test]
fn fail_on_loss_refuses_before_anything_is_written() {
    let info = info(
        TEST_CONTAINER,
        vec![
            video_stream(Codec::H264),
            audio_stream(Codec::Aac),
            audio_stream(Codec::Aac),
        ],
    );
    let run = Run {
        options: VideoOptions {
            fail_on_loss: true,
            ..Default::default()
        },
        ..Run::default()
    };
    let converted = convert(&info, &standard_packets(6, false), &run);

    assert_eq!(refusal_kind(&converted.result), "video-fidelity-loss");
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "Refusing to write '{}': the conversion would lose fidelity (video-streams-dropped). Nothing was written to that path.",
            converted.dir.path().join("out.tv").display()
        )
    );
    assert!(converted.muxer.begun.is_none());
    assert!(!converted.output.exists());
}

#[test]
fn fail_on_loss_allows_a_lossless_remux() {
    let run = Run {
        options: VideoOptions {
            fail_on_loss: true,
            ..Default::default()
        },
        ..Run::default()
    };
    convert(&standard_info(), &standard_packets(6, false), &run)
        .result
        .unwrap();
}

#[test]
fn converting_a_file_onto_itself_is_refused_before_it_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.tv");
    write_file(&path, &standard_info(), &standard_packets(6, false), &[]);
    let mut demuxer = TestDemuxer::open(&path);
    let mut muxer = TestMuxer::new();
    let error = Run::default()
        .execute(&path, &path, &mut demuxer, &mut muxer, |_| {})
        .unwrap_err();

    assert_eq!(error.kind(), "output-is-input");
    assert_eq!(demuxer.reads, 0);
}

#[test]
fn a_file_with_no_packets_is_an_empty_input() {
    let converted = convert(&standard_info(), &[], &Run::default());

    assert_eq!(refusal_kind(&converted.result), "empty-input");
    assert!(!converted.output.exists());
}

fn audio_only_caps() -> MuxerCaps {
    MuxerCaps {
        container: "M4A",
        codecs: vec![Codec::Aac],
        chapters: false,
        metadata: true,
        timed_text: false,
        audio_only: true,
    }
}

#[test]
fn an_audio_only_plan_without_an_audio_stream_is_refused() {
    let info = info(TEST_CONTAINER, vec![video_stream(Codec::H264)]);
    let description = describe(
        Path::new("in"),
        Path::new("out"),
        &info,
        &audio_only_caps(),
        &VideoOptions::default(),
    );

    match description {
        PlanDescription::Refuse(refusal) => assert_eq!(refusal.kind(), "video-no-audio-stream"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_audio_only_plan_copies_the_audio_and_does_not_count_the_video_as_lost() {
    let description = describe(
        Path::new("in"),
        Path::new("out"),
        &standard_info(),
        &audio_only_caps(),
        &VideoOptions::default(),
    );

    assert_eq!(
        description.to_string(),
        "Remux to M4A (beta): copy audio AAC (48,000 Hz, 2 channels)."
    );
}
