use iqleb_core::video::{
    Chapter, Codec, ColorRange, EditSegment, FrameRate, Hdr, Rotation, StreamDetail, StreamKind,
};

use super::support::*;

#[test]
fn a_remux_copies_every_packet_byte_for_byte_with_its_timestamps() {
    let packets = standard_packets(48, false);
    let converted = convert(&standard_info(), &packets, &Run::default());
    let report = converted.result.unwrap();

    let (info, copied) = read_back(&converted.output);
    assert_eq!(copied, packets);
    assert_eq!(info.streams, standard_info().streams);
    assert_eq!(report.packets_in, packets.len() as u64);
    assert_eq!(report.packets_copied, packets.len() as u64);
    assert_eq!(
        report.copied_streams,
        vec![StreamKind::Video, StreamKind::Audio]
    );
    assert!(report.notes.is_empty());
}

#[test]
fn b_frame_presentation_and_decode_timestamps_are_preserved() {
    let packets = standard_packets(40, true);
    let video: Vec<_> = packets.iter().filter(|p| p.stream == 0).collect();
    assert!(video.windows(2).any(|pair| pair[1].pts < pair[0].pts));

    let converted = convert(&standard_info(), &packets, &Run::default());
    converted.result.unwrap();

    let (_, copied) = read_back(&converted.output);
    assert_eq!(copied, packets);
}

#[test]
fn stream_properties_survive_unchanged() {
    let mut video = video_stream(Codec::Hevc);
    video.edit_list = vec![
        EditSegment {
            media_time: -1,
            duration: 6_000,
            rate_num: 1,
            rate_den: 0,
        },
        EditSegment {
            media_time: 3_000,
            duration: 90_000,
            rate_num: 1,
            rate_den: 0,
        },
    ];
    if let StreamDetail::Video(params) = &mut video.detail {
        params.frame_rate = FrameRate::Variable {
            average: Some((2_997, 100)),
        };
        params.rotation = Rotation::ThreeQuarters;
        params.color_range = ColorRange::Full;
        params.primaries = 9;
        params.transfer = 16;
        params.matrix = 9;
        params.hdr = Hdr {
            pq: true,
            hlg: false,
            mastering_display: true,
            content_light_level: true,
            dolby_vision: false,
        };
    }
    let info = info(TEST_CONTAINER, vec![video, audio_stream(Codec::Opus)]);
    let converted = convert(&info, &standard_packets(24, true), &Run::default());
    converted.result.unwrap();

    let (written, _) = read_back(&converted.output);
    assert_eq!(written.streams, info.streams);
    assert_eq!(converted.muxer.begun.unwrap().streams, info.streams);
}

#[test]
fn the_first_video_and_first_audio_are_kept_and_the_rest_are_counted() {
    let info = info(
        TEST_CONTAINER,
        vec![
            other_stream(StreamDetail::Subtitle),
            audio_stream(Codec::Aac),
            video_stream(Codec::H264),
            audio_stream(Codec::Mp3),
            video_stream(Codec::Vp9),
            other_stream(StreamDetail::Subtitle),
            other_stream(StreamDetail::Data),
            other_stream(StreamDetail::Attachment),
        ],
    );
    let mut packets = Vec::new();
    for (stream, frames) in [
        (0, 2),
        (1, 0),
        (2, 6),
        (3, 0),
        (4, 6),
        (5, 2),
        (6, 2),
        (7, 1),
    ] {
        if stream == 2 || stream == 4 {
            packets.extend(video_packets(stream, frames, false));
        } else if stream == 1 || stream == 3 {
            packets.extend(audio_packets(stream, 6));
        } else {
            packets.extend((0..frames).map(|n| iqleb_core::video::Packet {
                stream,
                pts: Some(n as i64),
                dts: Some(n as i64),
                duration: 1,
                keyframe: true,
                data: vec![n as u8],
            }));
        }
    }
    let converted = convert(&info, &packets, &Run::default());
    let report = converted.result.unwrap();

    let begun = converted.muxer.begun.unwrap();
    assert_eq!(begun.streams.len(), 2);
    assert_eq!(begun.streams[0].codec, Codec::Aac);
    assert_eq!(begun.streams[1].codec, Codec::H264);
    assert_eq!(report.dropped.video, 1);
    assert_eq!(report.dropped.audio, 1);
    assert_eq!(report.dropped.subtitle, 2);
    assert_eq!(report.dropped.data, 1);
    assert_eq!(report.dropped.attachment, 1);
    assert_eq!(report.notes.len(), 1);
    assert_eq!(report.notes[0].code(), "video-streams-dropped");
    assert_eq!(
        report.notes[0].sentence(),
        "Left out 1 video stream, 1 audio stream, 2 subtitle streams, 1 data stream, 1 attachment stream (stream 0 subtitle, stream 3 audio MP3, stream 4 video VP9, stream 5 subtitle, stream 6 data, stream 7 attachment): Iqleb copies one video stream and one audio stream, the first of each unless you select others."
    );
    assert!(converted.muxer.written.iter().all(|p| p.stream < 2));
    let kept = packets
        .iter()
        .filter(|p| p.stream == 1 || p.stream == 2)
        .count();
    assert_eq!(report.packets_copied, kept as u64);
    assert_eq!(report.packets_in, packets.len() as u64);
}

#[test]
fn a_video_only_file_remuxes_without_an_audio_stream() {
    let info = info(TEST_CONTAINER, vec![video_stream(Codec::Av1)]);
    let packets = video_packets(0, 10, false);
    let converted = convert(&info, &packets, &Run::default());
    let report = converted.result.unwrap();

    assert_eq!(report.copied_streams, vec![StreamKind::Video]);
    assert_eq!(read_back(&converted.output).1, packets);
}

#[test]
fn chapters_and_global_metadata_map_to_a_target_that_holds_them() {
    let mut info = standard_info();
    info.chapters = vec![
        Chapter {
            start_micros: 0,
            end_micros: 500_000,
            title: Some("Intro".to_string()),
        },
        Chapter {
            start_micros: 500_000,
            end_micros: 1_000_000,
            title: None,
        },
    ];
    info.metadata = vec![("title".to_string(), "Clip".to_string())];
    let converted = convert(&info, &standard_packets(30, false), &Run::default());
    let report = converted.result.unwrap();

    let (written, _) = read_back(&converted.output);
    assert_eq!(written.chapters, info.chapters);
    assert_eq!(written.metadata, info.metadata);
    assert!(report.notes.is_empty());
}
