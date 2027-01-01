use iqleb_core::audio::{AudioInspection, AudioTags, CodecInfo, SampleFormat, StreamInfo};

use super::support::{spec, write_ramp, TestDecoder, LOSSY};
use iqleb_core::audio::PcmDecoder;

fn tags() -> AudioTags {
    AudioTags {
        title: Some("T".to_string()),
        year: Some(2001),
        ..AudioTags::default()
    }
}

#[test]
fn inspection_reports_container_codec_duration_rate_channels_depth_and_tags() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(48_000, 2, SampleFormat::S16), 144_000);
    let decoder = TestDecoder::open_with_tags(&input, tags());
    let inspection = AudioInspection::from_stream(decoder.info(), decoder.tags());

    assert_eq!(inspection.container, "TESTCONTAINER");
    assert_eq!(inspection.codec, "TESTPCM");
    assert!(!inspection.lossy);
    assert_eq!(inspection.duration_seconds, Some(3.0));
    assert_eq!(inspection.sample_rate, 48_000);
    assert_eq!(inspection.channels, 2);
    assert_eq!(inspection.bit_depth, Some(16));
    assert_eq!(inspection.bitrate_bps, None);
    assert_eq!(inspection.tag_count, 2);
}

#[test]
fn a_lossy_stream_has_a_bitrate_and_no_bit_depth_and_may_lack_a_duration() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(44_100, 1, SampleFormat::S16), 10);
    let decoder = TestDecoder::open_as(&input, LOSSY, AudioTags::default());
    let info = StreamInfo {
        total_frames: None,
        bitrate_bps: Some(128_000),
        codec: CodecInfo {
            name: "TESTLOSSY",
            lossy: true,
        },
        ..decoder.info().clone()
    };
    let inspection = AudioInspection::from_stream(&info, decoder.tags());

    assert!(inspection.lossy);
    assert_eq!(inspection.duration_seconds, None);
    assert_eq!(inspection.bit_depth, None);
    assert_eq!(inspection.bitrate_bps, Some(128_000));
    assert_eq!(inspection.tag_count, 0);
}

#[test]
fn inspection_serialises_with_camel_case_keys() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::U8), 16_000);
    let decoder = TestDecoder::open_with_tags(&input, tags());
    let json =
        serde_json::to_value(AudioInspection::from_stream(decoder.info(), decoder.tags())).unwrap();

    assert_eq!(
        json,
        serde_json::json!({
            "container": "TESTCONTAINER",
            "codec": "TESTPCM",
            "lossy": false,
            "durationSeconds": 2.0,
            "sampleRate": 8000,
            "channels": 1,
            "bitDepth": 8,
            "bitrateBps": null,
            "tagCount": 2,
            "tags": [
                { "field": "title", "value": "T" },
                { "field": "year", "value": "2001" },
            ],
        })
    );
}
