use iqleb_core::video::Container;

use super::support::*;

fn with_audio(channels: u64) -> Vec<u8> {
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.audio_channels = Some(channels);
    mkv.build()
}

#[test]
fn a_damaged_channels_element_is_refused_before_any_packet_is_read() {
    for channels in [u64::from(u16::MAX), 1 << 20, u64::MAX] {
        let bytes = with_audio(channels);
        for target in [Container::Mp4, Container::Mkv] {
            let outcome = convert_bytes(&bytes, "mkv", target);
            assert_refused_with(&outcome, "video-channel-limit", &format!("{channels}"));
        }
    }
}

#[test]
fn the_default_ceiling_converts_and_one_channel_more_is_refused() {
    let at = convert_bytes(&with_audio(256), "mkv", Container::Mkv);
    at.result.expect("the ceiling converts");
    let over = convert_bytes(&with_audio(257), "mkv", Container::Mkv);
    assert_refused_with(&over, "video-channel-limit", "one channel over");
}

#[test]
fn a_lowered_ceiling_is_honoured_at_its_value_and_one_over() {
    let limits = limited(|l| l.max_channels = 8);
    convert_with(&with_audio(8), "mkv", Container::Mkv, &limits)
        .result
        .expect("eight channels at a ceiling of eight");
    let outcome = convert_with(&with_audio(9), "mkv", Container::Mkv, &limits);
    assert_refused_with(&outcome, "video-channel-limit", "nine channels");
}

#[test]
fn a_damaged_mp4_channel_count_is_refused() {
    let mut bytes = std::fs::read(fixture("mp4-h264-aac.mp4")).unwrap();
    let at = bytes.windows(4).position(|w| w == b"mp4a").unwrap() + 4 + 16;
    bytes[at..at + 2].copy_from_slice(&u16::MAX.to_be_bytes());
    for target in [Container::Mp4, Container::Mkv] {
        let outcome = convert_bytes(&bytes, "mp4", target);
        assert_refused_with(&outcome, "video-channel-limit", "mp4a channelcount");
    }
}
