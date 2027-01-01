use iqleb_core::video::{Codec, Container, StreamKind, VideoLimits};

use super::support::*;

#[test]
fn a_vob_without_encryption_yields_mpeg2_video_and_dvd_ac3() {
    let read = read_all(&fixture("vob-mpeg2-ac3.vob"), &VideoLimits::default()).unwrap();
    assert_eq!(read.info.container, "mpeg-ps");
    let kinds: Vec<_> = read.info.streams.iter().map(|s| s.codec.clone()).collect();
    assert_eq!(kinds, [Codec::Mpeg2Video, Codec::Ac3]);
    assert_eq!(stream_packets(&read.packets, 0).len(), 20);
    assert_eq!(read.damage.total(), 0);
    let keys = stream_packets(&read.packets, 0)
        .iter()
        .filter(|p| p.keyframe)
        .count();
    assert_eq!(keys, 2);
}

#[test]
fn pictures_without_a_presentation_timestamp_get_theirs_from_the_temporal_reference() {
    let read = read_all(&fixture("vob-mpeg2-ac3.vob"), &VideoLimits::default()).unwrap();
    let mut presented: Vec<i64> = stream_packets(&read.packets, 0)
        .iter()
        .map(|p| p.pts.unwrap())
        .collect();
    presented.sort_unstable();
    presented.dedup();
    assert_eq!(presented.len(), 20);
    let step = presented[1] - presented[0];
    assert!(presented.windows(2).all(|pair| pair[1] - pair[0] == step));
}

#[test]
fn navigation_packs_and_padding_are_skipped() {
    let read = read_all(&fixture("mpg-mpeg2-mp2.mpg"), &VideoLimits::default()).unwrap();
    assert_eq!(read.info.streams.len(), 2);
    assert_eq!(read.info.streams[1].codec, Codec::Mp2);
    assert_eq!(read.damage.total(), 0);
}

#[test]
fn a_program_stream_remuxes_into_mp4_and_mkv() {
    for name in ["vob-mpeg2-ac3.vob", "mpg-mpeg2-mp2.mpg"] {
        for target in [Container::Mp4, Container::Mkv] {
            let remuxed = remux(&fixture(name), target);
            let report = remuxed.result.unwrap();
            assert_eq!(
                report.copied_streams,
                [StreamKind::Video, StreamKind::Audio]
            );
            assert!(remuxed.output.exists());
        }
        let refused = remux(&fixture(name), Container::WebM);
        assert_eq!(refusal_kind(&refused.result), "video-codec-not-carried");
    }
}

#[test]
fn a_streams_that_appear_after_the_probe_are_ignored_not_misfiled() {
    let read = read_all(&fixture("vob-mpeg2-ac3.vob"), &VideoLimits::default()).unwrap();
    assert!(read
        .packets
        .iter()
        .all(|p| p.stream < read.info.streams.len()));
}
