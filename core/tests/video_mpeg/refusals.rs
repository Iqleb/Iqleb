use iqleb_core::video::{Container, VideoLimits};

use super::support::*;

fn remux_bytes(bytes: &[u8], name: &str, target: Container) -> Remuxed {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    std::fs::write(&input, bytes).unwrap();
    remux(&input, target)
}

fn assert_says(remuxed: &Remuxed, text: &str) {
    let message = remuxed.result.as_ref().unwrap_err().to_string();
    assert!(message.contains(text), "{message}");
}

#[test]
fn a_scrambled_transport_stream_is_refused_as_scrambled_and_nothing_is_written() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    let video = ts.video_pid();
    let index = ts
        .indices_of(video)
        .into_iter()
        .find(|i| ts.payload_offset(*i).is_some())
        .unwrap();
    ts.packet_mut(index)[3] |= 0xC0;
    let remuxed = remux_bytes(&ts.bytes(), "scrambled.ts", Container::Mp4);
    assert_eq!(refusal_kind(&remuxed.result), "video-protected");
    assert_says(&remuxed, "scrambled");
    assert!(!remuxed.output.exists());
}

#[test]
fn a_scrambled_pes_packet_is_refused() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    let video = ts.video_pid();
    let index = ts
        .indices_of(video)
        .into_iter()
        .filter(|i| ts.starts_unit(*i))
        .nth(3)
        .unwrap();
    let offset = ts.payload_offset(index).unwrap();
    ts.packet_mut(index)[offset + 6] |= 0x10;
    let remuxed = remux_bytes(&ts.bytes(), "scrambled-pes.ts", Container::Mkv);
    assert_eq!(refusal_kind(&remuxed.result), "video-protected");
}

fn css_vob() -> Vec<u8> {
    let mut bytes = std::fs::read(fixture("vob-mpeg2-ac3.vob")).unwrap();
    let mut patched = 0;
    let mut index = 0;
    while index + 8 < bytes.len() {
        if bytes[index..index + 4] == [0, 0, 1, 0xE0] && bytes[index + 6] >> 6 == 2 {
            bytes[index + 6] |= 0x10;
            patched += 1;
        }
        index += 1;
    }
    assert!(patched > 0);
    bytes
}

#[test]
fn a_css_scrambled_vob_is_refused_by_name_and_never_decrypted() {
    let remuxed = remux_bytes(&css_vob(), "protected.vob", Container::Mp4);
    assert_eq!(refusal_kind(&remuxed.result), "video-protected");
    assert_says(&remuxed, "DVD CSS");
    assert_says(&remuxed, "does not remove copy protection");
    assert!(!remuxed.output.exists());
}

#[test]
fn a_transport_stream_without_a_program_association_is_refused_by_name() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    for index in ts.indices_of(0) {
        ts.packet_mut(index)[2] = 0x55;
    }
    let remuxed = remux_bytes(&ts.bytes(), "no-pat.ts", Container::Mp4);
    assert_eq!(refusal_kind(&remuxed.result), "video-no-program");
    assert_says(&remuxed, "no MPEG program");
    assert!(!remuxed.output.exists());
}

#[test]
fn a_program_stream_with_no_elementary_stream_is_refused_by_name() {
    let mut bytes = Vec::new();
    for _ in 0..40 {
        bytes.extend_from_slice(&[0, 0, 1, 0xBA, 0x44, 0, 4, 0, 4, 1, 0, 0x89, 0xC3, 0xF8]);
    }
    let remuxed = remux_bytes(&bytes, "empty.mpg", Container::Mkv);
    assert_eq!(refusal_kind(&remuxed.result), "video-no-program");
}

#[test]
fn a_transport_stream_whose_pmt_lists_no_video_is_refused_as_having_no_video() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    let video = ts.video_pid();
    ts.edit_streams(|streams| streams.retain(|stream| stream.1 != video));
    let remuxed = remux_bytes(&ts.bytes(), "audio-only.ts", Container::Mp4);
    assert_eq!(refusal_kind(&remuxed.result), "video-no-video-stream");
}

#[test]
fn an_unsupported_first_audio_codec_is_named_in_the_refusal() {
    let mut ts = fixture_ts("m2ts-avchd-h264-ac3.m2ts");
    let audio = ts.audio_pid();
    ts.set_stream_type(audio, 0x82);
    let remuxed = remux_bytes(&ts.bytes(), "dts.m2ts", Container::Mp4);
    assert_eq!(refusal_kind(&remuxed.result), "video-codec-not-carried");
    assert_says(&remuxed, "DTS");
}

#[test]
fn mpeg_1_video_is_named_and_not_carried() {
    let remuxed = remux(&fixture("mpg-mpeg1-mp2.mpg"), Container::Mp4);
    assert_eq!(refusal_kind(&remuxed.result), "video-codec-not-carried");
    assert_says(&remuxed, "MPEG-1 video");
}

#[test]
fn dvb_subtitle_and_teletext_streams_are_dropped_and_counted() {
    let mut ts = fixture_ts("ts-mpeg2-mp2.ts");
    ts.add_streams(&[
        (
            0x06,
            0x300,
            vec![0x59, 0x08, b'e', b'n', b'g', 0x10, 0, 1, 0, 1],
        ),
        (0x06, 0x301, vec![0x56, 0x05, b'e', b'n', b'g', 0x09, 0x00]),
    ]);
    ts.push_pes(
        0x300,
        0xBD,
        Some(1_000_000),
        &[0x20, 0, 0x0F, 0x10, 0, 1, 0, 1],
    );
    ts.push_pes(0x301, 0xBD, Some(1_000_000), &[0x10, 0x02, 0x03, 0x04]);
    let read = read_bytes(&ts.bytes(), "subtitles.ts").unwrap();
    let kinds: Vec<_> = read.info.streams.iter().map(|s| s.kind().name()).collect();
    assert_eq!(kinds, ["video", "audio", "subtitle", "subtitle"]);
    let remuxed = remux_bytes(&ts.bytes(), "subtitles.ts", Container::Mkv);
    let report = remuxed.result.unwrap();
    assert_eq!(report.dropped.subtitle, 2);
    assert!(report.notes[0].sentence().contains("2 subtitle streams"));
}

#[test]
fn a_file_that_is_no_mpeg_stream_is_not_taken_for_one() {
    let error = read_bytes(
        b"MZ not a stream at all, merely text of some length",
        "x.ts",
    );
    assert!(error.is_err());
    let limits = VideoLimits::default();
    let error = read_bytes_with(&[0x47; 10], "short.ts", &limits);
    assert!(error.is_err());
}

#[test]
fn writing_a_transport_stream_is_not_offered() {
    assert!(Container::MpegTs.reads() && !Container::MpegTs.writes());
    assert!(Container::MpegPs.reads() && !Container::MpegPs.writes());
    assert!(iqleb_core::video::muxer_for(Container::MpegTs).is_none());
}
