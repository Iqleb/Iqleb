use iqleb_core::video::Container;

use super::support::*;

const HOUR_MS: u32 = 3_600_000;

fn recording(hours: u32) -> Mp4 {
    let mut mp4 = Mp4::samples(10, 100);
    mp4.stts = vec![(10, hours * HOUR_MS / 10)];
    mp4
}

fn mkv_recording(hours: u64) -> Mkv {
    let mut mkv = Mkv::new();
    mkv.clusters = vec![
        cluster(0, &frames(3, 10)),
        cluster(hours * u64::from(HOUR_MS), &frames(3, 10)),
    ];
    mkv
}

#[test]
fn a_twenty_three_hour_mp4_converts_and_a_twenty_five_hour_one_is_refused() {
    let report = convert_bytes(&recording(23).build(), "mp4", Container::Mkv)
        .result
        .unwrap();
    assert!(report.presented_micros >= 22 * 3_600_000_000);
    let outcome = convert_bytes(&recording(25).build(), "mp4", Container::Mkv);
    assert_refused_with(&outcome, "video-duration-limit", "25 hours");
}

#[test]
fn a_twenty_three_hour_mkv_converts_and_a_twenty_five_hour_one_is_refused() {
    convert_bytes(&mkv_recording(23).build(), "mkv", Container::Mp4)
        .result
        .unwrap();
    let outcome = convert_bytes(&mkv_recording(25).build(), "mkv", Container::Mp4);
    assert_refused_with(&outcome, "video-duration-limit", "25 hours");
}

#[test]
fn a_header_that_declares_twenty_five_hours_is_refused_before_a_packet_is_read() {
    let mkv = Mkv::with_blocks(&frames(3, 10));
    let mut info = el_uint(0x2A_D7B1, 1_000_000);
    info.extend(el(0x4489, &(25.0 * f64::from(HOUR_MS)).to_be_bytes()));
    let mut bytes = mkv.build();
    let at = bytes
        .windows(4)
        .position(|window| window == [0x15, 0x49, 0xA9, 0x66])
        .unwrap();
    let old = bytes[at + 4] as usize & 0x7F;
    bytes.splice(at + 5..at + 5 + old, info.clone());
    bytes[at + 4] = 0x80 | info.len() as u8;
    let outcome = convert_bytes(&bytes, "mkv", Container::Mp4);
    assert_refused_with(&outcome, "video-duration-limit", "declared 25 hours");
}

#[test]
fn a_million_samples_convert_and_report_the_hours_they_span() {
    let count = 1_000_000;
    let mut mp4 = Mp4::samples(count, 1);
    mp4.stts = vec![(count as u32, 33)];
    let report = convert_bytes(&mp4.build(), "mp4", Container::Mkv)
        .result
        .unwrap();
    assert_eq!(report.packets_copied, count as u64);
    assert!(report.presented_micros > 9 * 3_600_000_000 - 1);
}
