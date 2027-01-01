use iqleb_core::video::{Codec, Container, Muxer, Packet, StreamDetail, StreamKind, VideoLimits};

use super::support::*;

const TOLERANCE_MICROS: i64 = 12;
const TARGETS: [Container; 4] = [
    Container::Mp4,
    Container::Mov,
    Container::Mkv,
    Container::WebM,
];

fn check_pair(name: &str, target: Container) {
    let input = fixture(name);
    let limits = VideoLimits::default();
    let source = read_all(&input, &limits).unwrap();
    let remuxed = remux(&input, target);
    if !carried(&source.info, target) {
        assert_eq!(
            refusal_kind(&remuxed.result),
            "video-codec-not-carried",
            "{name} -> {target:?}"
        );
        assert!(!remuxed.output.exists());
        return;
    }
    remuxed
        .result
        .as_ref()
        .unwrap_or_else(|e| panic!("{name} -> {target:?}: {e}"));
    let output = read_all(&remuxed.output, &limits).unwrap();
    assert_eq!(output.info.container, target.name(), "{name}");
    let mut starts = Vec::new();
    for (slot, kind) in [StreamKind::Video, StreamKind::Audio]
        .into_iter()
        .enumerate()
    {
        let Some(stream) = first_of(&source.info, kind) else {
            continue;
        };
        let out_stream = first_of(&output.info, kind).unwrap();
        assert_eq!(out_stream, slot, "{name}");
        let a: Vec<&Packet> = stream_packets(&source.packets, stream);
        let b: Vec<&Packet> = stream_packets(&output.packets, out_stream);
        assert_eq!(
            a.len(),
            b.len(),
            "{name} -> {target:?} {kind:?} packet count"
        );
        let mut deltas = Vec::new();
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.data, y.data, "{name} -> {target:?} {kind:?} payload");
            if kind == StreamKind::Video {
                assert_eq!(x.keyframe, y.keyframe, "{name} -> {target:?} keyframe");
            }
            deltas.push(
                presented_micros(
                    &output.info.container,
                    &output.info.streams[out_stream],
                    y.pts.unwrap(),
                ) - presented_micros(
                    &source.info.container,
                    &source.info.streams[stream],
                    x.pts.unwrap(),
                ),
            );
        }
        let low = *deltas.iter().min().unwrap();
        let high = *deltas.iter().max().unwrap();
        assert!(
            high - low <= TOLERANCE_MICROS,
            "{name} -> {target:?} {kind:?} timing drifts by {}",
            high - low
        );
        starts.push(low);
        assert_eq!(
            output.info.streams[out_stream].codec, source.info.streams[stream].codec,
            "{name} -> {target:?} codec"
        );
        if kind == StreamKind::Video {
            assert_eq!(
                source.info.streams[stream].config.codec_private,
                output.info.streams[out_stream].config.codec_private,
                "{name} -> {target:?} decoder configuration"
            );
        }
        match (
            &source.info.streams[stream].detail,
            &output.info.streams[out_stream].detail,
        ) {
            (StreamDetail::Video(x), StreamDetail::Video(y)) => {
                assert_eq!((x.width, x.height), (y.width, y.height), "{name}")
            }
            (StreamDetail::Audio(x), StreamDetail::Audio(y)) => assert_eq!(x, y, "{name}"),
            _ => panic!("{name}: stream kinds differ"),
        }
    }
    if let [video, audio] = starts[..] {
        assert!(
            (video - audio).abs() <= TOLERANCE_MICROS,
            "{name} -> {target:?}: audio and video drift apart by {} us",
            video - audio
        );
    }
}

#[test]
fn every_fixture_remuxes_into_every_container_that_carries_its_codecs() {
    for name in all_fixtures() {
        for target in TARGETS {
            check_pair(name, target);
        }
    }
}

#[test]
fn the_earliest_chosen_stream_starts_at_zero() {
    for name in all_fixtures() {
        let read = read_all(&fixture(name), &VideoLimits::default()).unwrap();
        let mut earliest = i64::MAX;
        for kind in [StreamKind::Video, StreamKind::Audio] {
            let stream = first_of(&read.info, kind).unwrap();
            let first = stream_packets(&read.packets, stream)[0];
            let micros = read.info.streams[stream]
                .timebase
                .to_micros(first.dts.or(first.pts).unwrap());
            earliest = earliest.min(micros);
        }
        assert_eq!(earliest, 0, "{name}");
    }
}

#[test]
fn audio_and_video_keep_their_offset_from_the_source_timestamps() {
    let read = read_all(&fixture("ts-h264-aac-adts.ts"), &VideoLimits::default()).unwrap();
    let video = stream_packets(&read.packets, 0)[0];
    let audio = stream_packets(&read.packets, 1)[0];
    assert!(video.dts.is_some() && audio.dts.is_some());
    let video_start = read.info.streams[0].timebase.to_micros(video.pts.unwrap());
    let audio_start = read.info.streams[1].timebase.to_micros(audio.pts.unwrap());
    assert_eq!(video_start - audio_start, 21_333);
}

#[test]
fn a_clean_file_reports_no_damage() {
    for name in all_fixtures() {
        let read = read_all(&fixture(name), &VideoLimits::default()).unwrap();
        assert_eq!(read.damage.total(), 0, "{name}: {:?}", read.damage);
    }
}

#[test]
fn mp4_identifies_layer_two_before_remuxing() {
    let limits = VideoLimits::default();
    let mut source = read_all(&fixture("mp4-h264-aac.mp4"), &limits).unwrap();
    let audio = read_all(&fixture("ts-mpeg2-mp2.ts"), &limits).unwrap();
    source.info.streams[1] = audio.info.streams[1].clone();
    let mut muxer = iqleb_core::video::muxer_for(Container::Mp4).unwrap();
    let mut sink = std::io::Cursor::new(Vec::new());
    muxer.begin(&mut sink, &source.info).unwrap();
    let video_packet = stream_packets(&source.packets, 0)[0];
    let audio_packet = stream_packets(&audio.packets, 1)[0];
    muxer.write_packet(&mut sink, video_packet).unwrap();
    muxer.write_packet(&mut sink, audio_packet).unwrap();
    muxer.finish(&mut sink).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("layer2.mp4");
    std::fs::write(&input, sink.into_inner()).unwrap();

    let read = read_all(&input, &limits).unwrap();
    assert_eq!(read.info.streams[1].codec, Codec::Mp2);
    let mkv = remux(&input, Container::Mkv);
    mkv.result.unwrap();
    let output = read_all(&mkv.output, &limits).unwrap();
    assert_eq!(output.info.streams[1].codec, Codec::Mp2);
    assert_eq!(
        stream_packets(&output.packets, 1)[0].data,
        audio_packet.data
    );
    let mov = remux(&input, Container::Mov);
    assert_eq!(refusal_kind(&mov.result), "video-codec-not-carried");
    assert!(mov.result.unwrap_err().to_string().contains("MP2"));
    assert!(!mov.output.exists());
}

#[test]
fn identifying_mpeg_audio_keeps_the_first_fragment() {
    let path = fixture("mp4-fragmented.mp4");
    let source = read_all(&path, &VideoLimits::default()).unwrap();
    let mut bytes = std::fs::read(path).unwrap();
    let audio = &stream_packets(&source.packets, 1)[0].data;
    let offset = bytes
        .windows(audio.len())
        .position(|slice| slice == audio.as_slice())
        .unwrap();
    let descriptor = bytes.windows(4).position(|slice| slice == b"esds").unwrap();
    let object = descriptor
        + bytes[descriptor..]
            .windows(2)
            .position(|slice| slice == [0x40, 0x15])
            .unwrap();
    bytes[object] = 0x69;
    bytes[offset..offset + 4].copy_from_slice(&[0xFF, 0xF5, 0x24, 0xC0]);
    let read = read_bytes(&bytes, "fragmented.mp4").unwrap();
    assert_eq!(read.info.streams[1].codec, Codec::Mp2);
    assert_eq!(read.packets.len(), source.packets.len());
    for (before, after) in source.packets.iter().zip(read.packets) {
        assert_eq!(
            (before.stream, before.pts, before.dts),
            (after.stream, after.pts, after.dts)
        );
    }
}
