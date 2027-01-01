use iqleb_core::video::{
    open_demuxer, read_failure, Codec, CodecError, Container, Packet, StreamKind, VideoLimits,
    VideoOptions,
};
use iqleb_core::ConversionCancellation;

use super::support::*;

fn brand_of(path: &std::path::Path) -> (String, Option<String>) {
    let (info, _) = read_all(path, &VideoLimits::default()).unwrap();
    (info.container, info.brand)
}

fn subtitle_packets(path: &std::path::Path) -> (usize, Vec<Packet>) {
    let (info, packets) = read_all(path, &VideoLimits::default()).unwrap();
    let stream = first_of(&info, StreamKind::Subtitle).unwrap();
    (
        stream,
        packets.into_iter().filter(|p| p.stream == stream).collect(),
    )
}

#[test]
fn the_ftyp_brand_decides_the_container_whatever_the_extension() {
    for (name, container, brand) in [
        ("phone-h263-amr.3gp", "3gp", "3gp4"),
        ("phone-mpeg4-aac.3g2", "3g2", "3g2a"),
        ("itunes-h264-aac.m4v", "m4v", "M4V"),
        ("mp4-h264-aac-renamed.m4v", "mp4", "isom"),
        ("mov-hevc-aac-rotated.mov", "mov", "qt"),
    ] {
        assert_eq!(
            brand_of(&fixture(name)),
            (container.to_string(), Some(brand.to_string())),
            "{name}"
        );
    }
}

#[test]
fn each_target_writes_its_own_brand() {
    for (source, target, container, brand) in [
        ("mp4-h264-aac.mp4", Container::ThreeGp, "3gp", "3gp6"),
        ("phone-h263-amr.3gp", Container::ThreeGp, "3gp", "3gp4"),
        ("phone-h263-amr.3gp", Container::ThreeG2, "3g2", "3g2a"),
        ("phone-h263-amr.3gp", Container::M4v, "m4v", "M4V"),
        ("itunes-h264-aac.m4v", Container::Mp4, "mp4", "isom"),
    ] {
        let remuxed = remux(&fixture(source), target);
        remuxed.result.unwrap();
        assert_eq!(
            brand_of(&remuxed.output),
            (container.to_string(), Some(brand.to_string())),
            "{source} -> {target:?}"
        );
    }
}

#[test]
fn an_hevc_source_cannot_be_written_as_3gp_and_nothing_is_written() {
    for target in [Container::ThreeGp, Container::ThreeG2] {
        let remuxed = remux(&fixture("mov-hevc-aac-rotated.mov"), target);
        let error = remuxed.result.as_ref().unwrap_err();
        assert_eq!(error.kind(), "video-codec-not-carried");
        assert!(error.to_string().ends_with(&format!(
            "{} cannot carry HEVC streams, and Iqleb copies packets without re-encoding them. Choose a container that carries HEVC.",
            target.label()
        )));
        assert!(!remuxed.output.exists());
    }
}

#[test]
fn a_3gp_target_takes_only_the_3gpp_codec_set() {
    for (name, codec) in [
        ("mp4-vp9-opus.mp4", "VP9"),
        ("mp4-h264-flac.mp4", "FLAC"),
        ("mkv-h264-flac.mkv", "FLAC"),
        ("mp4-mpeg2-mp3.mp4", "MPEG-2 video"),
    ] {
        let remuxed = remux(&fixture(name), Container::ThreeGp);
        let error = remuxed.result.as_ref().unwrap_err();
        assert_eq!(error.kind(), "video-codec-not-carried", "{name}");
        assert!(
            error
                .to_string()
                .contains(&format!("3GP cannot carry {codec} streams")),
            "{name}"
        );
        assert!(!remuxed.output.exists());
    }
    for name in ["mp4-h264-aac.mp4", "mov-mpeg4-alac.mov"] {
        let (info, _) = read_all(&fixture(name), &VideoLimits::default()).unwrap();
        let carried = carried(&info, Container::ThreeGp);
        assert_eq!(
            remux(&fixture(name), Container::ThreeGp).result.is_ok(),
            carried,
            "{name}"
        );
    }
}

#[test]
fn h263_and_amr_stay_out_of_matroska_and_webm() {
    for target in [Container::Mkv, Container::WebM] {
        let remuxed = remux(&fixture("phone-h263-amr.3gp"), target);
        let error = remuxed.result.as_ref().unwrap_err();
        assert_eq!(error.kind(), "video-codec-not-carried");
        assert!(error.to_string().contains("cannot carry H.263 streams"));
        assert!(!remuxed.output.exists());
    }
}

#[test]
fn the_phone_codecs_keep_every_packet_through_mp4_and_mov() {
    let limits = VideoLimits::default();
    let (source, packets) = read_all(&fixture("phone-h263-amr.3gp"), &limits).unwrap();
    assert_eq!(source.streams[0].codec, Codec::H263);
    assert_eq!(source.streams[1].codec, Codec::AmrNb);
    for target in [Container::Mp4, Container::Mov, Container::M4v] {
        let remuxed = remux(&fixture("phone-h263-amr.3gp"), target);
        remuxed.result.unwrap();
        let (_, out) = read_all(&remuxed.output, &limits).unwrap();
        let payloads = |list: &[Packet]| list.iter().map(|p| p.data.clone()).collect::<Vec<_>>();
        assert_eq!(payloads(&packets), payloads(&out), "{target:?}");
        let back = remux(&remuxed.output, Container::ThreeGp);
        back.result.unwrap();
        let (_, again) = read_all(&back.output, &limits).unwrap();
        assert_eq!(payloads(&packets), payloads(&again), "{target:?} back");
    }
}

#[test]
fn timed_text_travels_between_the_containers_that_hold_it() {
    let (_, source) = subtitle_packets(&fixture("phone-h263-amr-text.3gp"));
    assert!(source.len() >= 2);
    for target in [
        Container::Mp4,
        Container::Mov,
        Container::ThreeGp,
        Container::ThreeG2,
        Container::M4v,
    ] {
        let remuxed = remux(&fixture("phone-h263-amr-text.3gp"), target);
        let report = remuxed.result.unwrap();
        assert!(report.notes.is_empty(), "{target:?}");
        let (_, text) = subtitle_packets(&remuxed.output);
        assert_eq!(
            text.iter().map(|p| p.data.clone()).collect::<Vec<_>>(),
            source.iter().map(|p| p.data.clone()).collect::<Vec<_>>(),
            "{target:?}"
        );
        assert_eq!(
            text.iter().map(|p| p.pts).collect::<Vec<_>>(),
            source.iter().map(|p| p.pts).collect::<Vec<_>>(),
            "{target:?}"
        );
    }
}

#[test]
fn timed_text_is_counted_as_dropped_where_the_target_cannot_hold_it() {
    for target in [Container::Mkv, Container::WebM] {
        let remuxed = remux(&fixture("mp4-h264-aac-timed-text.mp4"), target);
        if target == Container::WebM {
            assert_eq!(
                remuxed.result.unwrap_err().kind(),
                "video-codec-not-carried"
            );
            continue;
        }
        let report = remuxed.result.unwrap();
        assert_eq!(report.notes.len(), 1);
        assert_eq!(report.notes[0].code(), "video-streams-dropped");
        let (info, _) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
        assert!(first_of(&info, StreamKind::Subtitle).is_none());
    }
    let remuxed = remux(
        &fixture("mkv-h264-two-aac-subtitle.mkv"),
        Container::ThreeGp,
    );
    let report = remuxed.result.unwrap();
    assert_eq!(report.notes.len(), 1);
    assert_eq!(report.notes[0].code(), "video-streams-dropped");
    let (info, _) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
    assert_eq!(info.streams.len(), 2);
}

#[test]
fn a_fail_on_loss_remux_refuses_when_timed_text_would_be_dropped() {
    let remuxed = remux_with(
        &fixture("mkv-h264-two-aac-subtitle.mkv"),
        Container::ThreeGp,
        &VideoLimits::default(),
        &VideoOptions {
            fail_on_loss: true,
            ..VideoOptions::default()
        },
        &ConversionCancellation::new(),
    );
    assert_eq!(remuxed.result.unwrap_err().kind(), "video-fidelity-loss");
}

#[test]
fn fairplay_protected_input_is_refused_by_name() {
    let path = fixture("itunes-h264-fairplay.m4v");
    let error = match open_demuxer(&path, &VideoLimits::default()) {
        Err(error) => error,
        Ok(_) => panic!("a protected file opened"),
    };
    assert!(matches!(error, CodecError::Protected("FairPlay")));
    let refusal = read_failure(&path, error);
    assert_eq!(refusal.kind(), "video-protected");
    let text = refusal.to_string();
    assert!(text.contains("FairPlay"), "{text}");
    assert!(text.contains("does not remove copy protection"), "{text}");
}
