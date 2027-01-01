use std::path::PathBuf;

use iqleb_core::video::{
    AudioParams, Chapter, Codec, ColorRange, ContainerInfo, Demuxer, EditSegment, FrameRate, Hdr,
    Rotation, StreamDetail, StreamInfo, VideoInspection, VideoParams,
};

use super::support::*;

fn video(codec: Codec, edit: impl FnOnce(&mut VideoParams)) -> StreamInfo {
    let mut stream = video_stream(codec);
    if let StreamDetail::Video(params) = &mut stream.detail {
        edit(params);
    }
    stream
}

fn fixtures() -> Vec<(&'static str, ContainerInfo)> {
    let mut mp4 = info(
        "mp4",
        vec![video_stream(Codec::H264), audio_stream(Codec::Aac)],
    );
    mp4.duration_micros = Some(12_500_000);
    mp4.bitrate_bps = Some(4_128_000);

    let mut mkv = info(
        "mkv",
        vec![
            video(Codec::Vp9, |v| {
                v.frame_rate = FrameRate::Variable {
                    average: Some((2_997, 100)),
                };
                v.rotation = Rotation::Quarter;
                v.width = 1080;
                v.height = 1920;
            }),
            audio_stream(Codec::Opus),
            audio_stream(Codec::Vorbis),
            other_stream(StreamDetail::Subtitle),
        ],
    );
    mkv.duration_micros = Some(95_040_000);
    mkv.chapters = vec![
        Chapter {
            start_micros: 0,
            end_micros: 60_000_000,
            title: Some("One".to_string()),
        },
        Chapter {
            start_micros: 60_000_000,
            end_micros: 95_040_000,
            title: None,
        },
    ];
    mkv.metadata = vec![("title".to_string(), "Clip".to_string())];

    let mut webm = info(
        "webm",
        vec![
            video(Codec::Av1, |v| {
                v.width = 3840;
                v.height = 2160;
                v.color_range = ColorRange::Full;
                v.primaries = 9;
                v.transfer = 16;
                v.matrix = 9;
                v.hdr = Hdr {
                    pq: true,
                    mastering_display: true,
                    content_light_level: true,
                    ..Hdr::default()
                };
            }),
            audio_stream(Codec::Opus),
        ],
    );
    webm.duration_micros = Some(30_000_000);

    let mut mov_video = video_stream(Codec::Hevc);
    mov_video.edit_list = vec![
        EditSegment {
            media_time: -1,
            duration: 6_000,
            rate_num: 1,
            rate_den: 0,
        },
        EditSegment {
            media_time: 3_000,
            duration: 900_000,
            rate_num: 1,
            rate_den: 0,
        },
    ];
    let mov = info("mov", vec![mov_video, audio_stream(Codec::Aac)]);

    let mut mp4_video_only = info("mp4", vec![video_stream(Codec::Mpeg4Visual)]);
    mp4_video_only.duration_micros = Some(1_000_000);

    let avi = info(
        "avi",
        vec![video_stream(Codec::H264), audio_stream(Codec::Mp3)],
    );
    let uncarried = info(
        "mp4",
        vec![
            video_stream(Codec::Other("VC-1".to_string())),
            audio_stream(Codec::Aac),
        ],
    );
    let audio_only = info(
        "mkv",
        vec![StreamInfo {
            declared_packets: None,
            ..audio_stream(Codec::Flac)
        }],
    );
    let mut dolby = info(
        "mp4",
        vec![
            video(Codec::Hevc, |v| {
                v.hdr = Hdr {
                    hlg: true,
                    dolby_vision: true,
                    ..Hdr::default()
                };
            }),
            StreamInfo {
                detail: StreamDetail::Audio(AudioParams {
                    sample_rate: 44_100,
                    channels: 6,
                }),
                ..audio_stream(Codec::Aac)
            },
        ],
    );
    dolby.duration_micros = Some(7_200_000_000);

    vec![
        ("mp4-h264-aac-constant-rate", mp4),
        ("mkv-vp9-opus-variable-rate-rotated", mkv),
        ("webm-av1-hdr10", webm),
        ("mov-hevc-edit-list", mov),
        ("mp4-mpeg4-visual-video-only", mp4_video_only),
        ("avi-unsupported-container", avi),
        ("mp4-codec-no-container-carries", uncarried),
        ("mkv-audio-only", audio_only),
        ("mp4-hevc-hlg-dolby-vision", dolby),
    ]
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/video_pipeline/golden")
        .join(format!("{name}.json"))
}

fn inspected(info: &ContainerInfo) -> serde_json::Value {
    let (_dir, input, _) = prepare(info, &[], &[]);
    let demuxer = TestDemuxer::open(&input);
    serde_json::to_value(VideoInspection::from_info(demuxer.info())).unwrap()
}

#[test]
fn inspect_json_matches_the_golden_output_of_every_fixture() {
    for (name, info) in fixtures() {
        let actual = inspected(&info);
        let path = golden_path(name);
        if std::env::var_os("IQLEB_BLESS_GOLDEN").is_some() {
            std::fs::write(&path, serde_json::to_string_pretty(&actual).unwrap() + "\n").unwrap();
        }
        let expected: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(actual, expected, "{name}");
    }
}

#[test]
fn every_golden_file_belongs_to_a_fixture() {
    let names: Vec<_> = fixtures()
        .into_iter()
        .map(|(name, _)| format!("{name}.json"))
        .collect();
    let dir = golden_path("x").parent().unwrap().to_path_buf();
    let mut on_disk: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    on_disk.sort();
    let mut expected = names;
    expected.sort();

    assert_eq!(on_disk, expected);
}

#[test]
fn remux_targets_list_the_beta_containers_that_carry_the_chosen_video_and_audio() {
    let targets = |info: &ContainerInfo| VideoInspection::from_info(info).remux_targets;

    assert_eq!(
        targets(&standard_info()),
        ["mp4", "mov", "mkv", "3gp", "3g2", "m4v"]
    );
    assert_eq!(
        targets(&info(
            "mp4",
            vec![video_stream(Codec::H264), audio_stream(Codec::Aac)]
        )),
        ["mov", "mkv", "3gp", "3g2", "m4v"]
    );
    assert_eq!(
        targets(&info(
            "mkv",
            vec![video_stream(Codec::Vp9), audio_stream(Codec::Opus)]
        )),
        ["mp4", "webm", "m4v"]
    );
    assert_eq!(
        targets(&info("avi", vec![video_stream(Codec::H264)])),
        Vec::<&str>::new()
    );
}

#[test]
fn only_the_first_video_and_first_audio_stream_are_selected() {
    let inspection = VideoInspection::from_info(&info(
        TEST_CONTAINER,
        vec![
            audio_stream(Codec::Aac),
            video_stream(Codec::H264),
            video_stream(Codec::Vp9),
            audio_stream(Codec::Mp3),
        ],
    ));

    let selected: Vec<_> = inspection.streams.iter().map(|s| s.selected).collect();
    assert_eq!(selected, [true, true, false, false]);
}

#[test]
fn streams_that_only_the_source_container_carries_are_selected() {
    let inspection = VideoInspection::from_info(&info(
        "mkv",
        vec![video_stream(Codec::Vp8), audio_stream(Codec::Aac)],
    ));

    assert!(inspection.streams.iter().all(|stream| stream.selected));
    assert_eq!(inspection.remux_targets, Vec::<&str>::new());
}
