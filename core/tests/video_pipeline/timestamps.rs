use iqleb_core::video::{rescale, Packet, Timebase};

use super::support::*;

#[test]
fn rescaling_rounds_half_away_from_zero_and_never_overflows() {
    let ms = Timebase { num: 1, den: 1_000 };
    let ntsc = Timebase {
        num: 1_001,
        den: 30_000,
    };

    assert_eq!(rescale(1_000, ms, Timebase::MICROS), 1_000_000);
    assert_eq!(rescale(1, ntsc, ms), 33);
    assert_eq!(rescale(-1, ntsc, ms), -33);
    assert_eq!(
        rescale(3, Timebase { num: 1, den: 4 }, Timebase { num: 1, den: 2 }),
        2
    );
    assert_eq!(
        rescale(-3, Timebase { num: 1, den: 4 }, Timebase { num: 1, den: 2 }),
        -2
    );
    assert_eq!(
        rescale(
            i64::MAX,
            Timebase {
                num: 1_000_000,
                den: 1
            },
            ms
        ),
        i64::MAX
    );
    assert_eq!(
        rescale(
            i64::MIN,
            Timebase {
                num: 1_000_000,
                den: 1
            },
            ms
        ),
        i64::MIN
    );
}

#[test]
fn timebases_compare_across_different_units_without_rounding() {
    let (video, audio) = (VIDEO_TIMEBASE, AUDIO_TIMEBASE);

    assert_eq!(
        video.compare(90_000, audio, 48_000),
        std::cmp::Ordering::Equal
    );
    assert_eq!(
        video.compare(89_999, audio, 48_000),
        std::cmp::Ordering::Less
    );
    assert_eq!(
        video.compare(90_001, audio, 48_000),
        std::cmp::Ordering::Greater
    );
    assert_eq!(Timebase::new(0, 5), None);
}

fn tamper_with(reordered: bool, edit: impl FnOnce(&mut Vec<Packet>)) -> Converted {
    let mut packets = video_packets(0, 8, reordered);
    edit(&mut packets);
    let info = info(
        TEST_CONTAINER,
        vec![video_stream(iqleb_core::video::Codec::H264)],
    );
    convert(&info, &packets, &Run::default())
}

fn tamper(edit: impl FnOnce(&mut Vec<Packet>)) -> Converted {
    tamper_with(true, edit)
}

#[test]
fn a_packet_without_any_timestamp_is_refused_and_not_invented() {
    let converted = tamper(|packets| {
        packets[3].pts = None;
        packets[3].dts = None;
    });

    assert_eq!(refusal_kind(&converted.result), "video-timestamps");
    assert_eq!(
        refusal_text(&converted.result),
        format!(
            "'{}' has a packet with no timestamp in stream 0. Iqleb copies timestamps unchanged and does not repair them.",
            converted.dir.path().join("in.tv").display()
        )
    );
    assert!(!converted.output.exists());
}

#[test]
fn decode_timestamps_that_go_backwards_are_refused() {
    let converted = tamper(|packets| packets[4].dts = Some(0));

    assert_eq!(refusal_kind(&converted.result), "video-timestamps");
    assert!(
        refusal_text(&converted.result).contains("decode timestamps that go backwards in stream 0")
    );
}

#[test]
fn a_frame_presented_before_it_is_decoded_is_refused() {
    let converted = tamper(|packets| packets[2].pts = Some(packets[2].dts.unwrap() - 1));

    assert_eq!(refusal_kind(&converted.result), "video-timestamps");
    assert!(refusal_text(&converted.result)
        .contains("a frame presented before it is decoded in stream 0"));
}

#[test]
fn equal_decode_timestamps_and_a_missing_dts_with_a_pts_are_accepted() {
    let converted = tamper_with(false, |packets| {
        packets[1].dts = packets[0].dts;
        packets[5].dts = None;
    });

    converted.result.unwrap();
}

#[test]
fn presentation_times_without_decode_times_may_arrive_in_decode_order() {
    let converted = tamper(|packets| {
        for packet in packets.iter_mut() {
            packet.dts = None;
        }
    });

    let report = converted.result.unwrap();
    assert_eq!(report.packets_copied, 8);
}
