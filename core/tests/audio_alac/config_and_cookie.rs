use iqleb_core::audio::{AlacEncoder, FRAME_FRAMES};

use super::support::{config, encode_all, signal, Cookie, Kind};

#[test]
fn unsupported_depths_and_channel_counts_are_refused() {
    for depth in [0, 8, 12, 15, 17, 18, 23, 25, 31, 33, 64] {
        assert!(AlacEncoder::new(config(2, depth)).is_err(), "{depth}");
    }
    for channels in [0, 9, 32] {
        assert!(
            AlacEncoder::new(config(channels, 16)).is_err(),
            "{channels}"
        );
    }
}

#[test]
fn a_packet_must_hold_whole_frames_between_one_and_the_frame_length() {
    let mut encoder = AlacEncoder::new(config(2, 16)).unwrap();
    assert!(encoder.encode_packet(&[]).is_err());
    assert!(encoder.encode_packet(&[0; 3]).is_err());
    assert!(encoder
        .encode_packet(&vec![0; (FRAME_FRAMES + 1) * 2])
        .is_err());
    assert!(encoder.encode_packet(&vec![0; FRAME_FRAMES * 2]).is_ok());
}

#[test]
fn the_cookie_reports_the_stream_parameters_in_big_endian_order() {
    let samples = signal(Kind::Tone, 24, 2, FRAME_FRAMES * 2 + 17);
    let (cookie, packets) = encode_all(config(2, 24), &samples);
    assert_eq!(cookie.len(), 24);
    let parsed = Cookie::parse(&cookie);
    assert_eq!(parsed.frame_length, 4_096);
    assert_eq!(cookie[4], 0);
    assert_eq!(parsed.bit_depth, 24);
    assert_eq!((parsed.pb, parsed.mb, parsed.kb), (40, 10, 14));
    assert_eq!(parsed.channels, 2);
    assert_eq!(parsed.max_run, 255);
    assert_eq!(
        parsed.max_frame_bytes as usize,
        packets.iter().map(Vec::len).max().unwrap()
    );
    assert_eq!(parsed.sample_rate, 44_100);
    let total: usize = packets.iter().map(Vec::len).sum();
    let seconds = (FRAME_FRAMES * 2 + 17) as f64 / 44_100.0;
    assert_eq!(
        parsed.average_bit_rate,
        (total as f64 * 8.0 / seconds) as u32
    );
}

#[test]
fn a_cookie_before_any_packet_has_zero_sizes_and_rates() {
    let encoder = AlacEncoder::new(config(1, 16)).unwrap();
    let parsed = Cookie::parse(&encoder.cookie());
    assert_eq!((parsed.max_frame_bytes, parsed.average_bit_rate), (0, 0));
}

#[test]
fn multichannel_cookies_append_the_channel_layout_atom() {
    let tags = [
        (3, (113 << 16) | 3),
        (4, (116 << 16) | 4),
        (5, (120 << 16) | 5),
        (6, (124 << 16) | 6),
        (7, (142 << 16) | 7),
        (8, (127 << 16) | 8),
    ];
    for (channels, tag) in tags {
        let cookie = AlacEncoder::new(config(channels, 16)).unwrap().cookie();
        assert_eq!(cookie.len(), 48, "{channels}");
        assert_eq!(&cookie[24..28], &24_u32.to_be_bytes());
        assert_eq!(&cookie[28..32], b"chan");
        assert_eq!(&cookie[32..36], &[0; 4]);
        assert_eq!(&cookie[36..40], &(tag as u32).to_be_bytes());
        assert_eq!(&cookie[40..48], &[0; 8]);
    }
}

#[test]
fn mono_and_stereo_cookies_have_no_layout_atom() {
    for channels in [1, 2] {
        assert_eq!(
            AlacEncoder::new(config(channels, 16))
                .unwrap()
                .cookie()
                .len(),
            24
        );
    }
}
