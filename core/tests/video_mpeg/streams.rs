use iqleb_core::video::{Codec, FrameRate, StreamDetail, StreamKind, VideoLimits};

use super::support::*;

fn read(name: &str) -> Read {
    read_all(&fixture(name), &VideoLimits::default()).unwrap()
}

fn video(read: &Read) -> (&Codec, u32, u32, FrameRate) {
    let stream = &read.info.streams[first_of(&read.info, StreamKind::Video).unwrap()];
    let StreamDetail::Video(params) = &stream.detail else {
        panic!("not video")
    };
    (
        &stream.codec,
        params.width,
        params.height,
        params.frame_rate,
    )
}

fn audio(read: &Read, index: usize) -> (&Codec, u32, u16, &[u8]) {
    let stream = &read.info.streams[index];
    let StreamDetail::Audio(params) = &stream.detail else {
        panic!("not audio")
    };
    (
        &stream.codec,
        params.sample_rate,
        params.channels,
        &stream.config.codec_private,
    )
}

#[test]
fn an_adts_aac_transport_stream_names_its_streams_and_builds_the_decoder_configuration() {
    let read = read("ts-h264-aac-adts.ts");
    assert_eq!(read.info.container, "mpeg-ts");
    let (codec, width, height, rate) = video(&read);
    assert_eq!((codec, width, height), (&Codec::H264, 64, 48));
    assert_eq!(rate, FrameRate::Constant { num: 10, den: 1 });
    let (codec, sample_rate, channels, config) = audio(&read, 1);
    assert_eq!((codec, sample_rate, channels), (&Codec::Aac, 48_000, 2));
    assert_eq!(config, &[0x11, 0x90]);
    let avcc = &read.info.streams[0].config.codec_private;
    assert_eq!(avcc[0], 1);
    assert_eq!(avcc[4] & 3, 3);
}

#[test]
fn a_latm_stream_yields_the_same_configuration_as_adts() {
    let adts = read("ts-h264-aac-adts.ts");
    let latm = read("ts-h264-aac-latm.ts");
    assert_eq!(audio(&latm, 1), audio(&adts, 1));
    let a = stream_packets(&adts.packets, 1);
    let b = stream_packets(&latm.packets, 1);
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x.data, y.data);
        assert_eq!(x.pts, y.pts);
    }
}

#[test]
fn a_bdav_file_reads_like_a_transport_stream_and_keeps_interlaced_video() {
    let read = read("m2ts-avchd-h264-ac3.m2ts");
    assert_eq!(read.info.container, "mpeg-ts");
    let (codec, width, height, rate) = video(&read);
    assert_eq!((codec, width, height), (&Codec::H264, 64, 64));
    assert_eq!(rate, FrameRate::Constant { num: 25, den: 1 });
    let (codec, sample_rate, channels, config) = audio(&read, 1);
    assert_eq!((codec, sample_rate, channels), (&Codec::Ac3, 48_000, 2));
    assert_eq!(config.len(), 3);
    let sps = &read.info.streams[0].config.codec_private[8..];
    assert_eq!(sps[0] & 0x1F, 7);
}

#[test]
fn hevc_gets_a_decoder_configuration_record() {
    let read = read("ts-hevc-aac.ts");
    let (codec, width, height, _) = video(&read);
    assert_eq!((codec, width, height), (&Codec::Hevc, 64, 48));
    let hvcc = &read.info.streams[0].config.codec_private;
    assert_eq!(hvcc[0], 1);
    assert_eq!(hvcc[21] & 3, 3);
    assert_eq!(hvcc[22], 3);
}

#[test]
fn enhanced_ac3_and_layer_two_audio_are_named() {
    let eac3 = read("ts-h264-eac3.ts");
    let (codec, rate, channels, config) = audio(&eac3, 1);
    assert_eq!(
        (codec, rate, channels, config.len()),
        (&Codec::Eac3, 48_000, 2, 5)
    );
    let mp2 = read("ts-mpeg2-mp2.ts");
    let (codec, rate, channels, _) = audio(&mp2, 1);
    assert_eq!((codec, rate, channels), (&Codec::Mp2, 48_000, 2));
    let (codec, width, height, rate) = video(&mp2);
    assert_eq!((codec, width, height), (&Codec::Mpeg2Video, 64, 48));
    assert_eq!(rate, FrameRate::Constant { num: 10, den: 1 });
}

#[test]
fn a_satellite_recording_lists_every_audio_stream_and_copies_the_first() {
    let read = read("ts-satellite-mpeg2-ac3-mp2.ts");
    let kinds: Vec<_> = read.info.streams.iter().map(|s| s.codec.clone()).collect();
    assert_eq!(kinds, [Codec::Mpeg2Video, Codec::Ac3, Codec::Mp2]);
    let remuxed = remux(
        &fixture("ts-satellite-mpeg2-ac3-mp2.ts"),
        iqleb_core::video::Container::Mkv,
    );
    let report = remuxed.result.unwrap();
    assert_eq!(report.dropped.audio, 1);
    assert_eq!(report.notes.len(), 1);
    assert_eq!(report.notes[0].code(), "video-streams-dropped");
}

#[test]
fn the_declared_duration_comes_from_the_last_timestamps() {
    for (name, seconds) in [
        ("ts-h264-aac-adts.ts", 1.9),
        ("ts-pts-rollover.ts", 6.0),
        ("vob-mpeg2-ac3.vob", 1.95),
        ("mpg-mpeg2-mp2.mpg", 1.96),
    ] {
        let read = read(name);
        let micros = read.info.duration_micros.unwrap() as f64 / 1e6;
        assert!((micros - seconds).abs() < 0.2, "{name}: {micros}");
    }
}
