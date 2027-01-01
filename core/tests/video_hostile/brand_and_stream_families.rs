use std::io::Write;

use iqleb_core::video::{open_demuxer, Container, Demuxer, VideoLimits};

use super::support::*;
use crate::common::cut_file::assert_cut_is_seen;
use crate::common::parallel;

fn families() -> Vec<&'static str> {
    BRAND_FIXTURES.into_iter().chain(MPEG_FIXTURES).collect()
}

fn targets(name: &str) -> [Container; 2] {
    match extension_of(name) {
        "3gp" | "3g2" | "m4v" => [Container::Mkv, Container::ThreeGp],
        _ => [Container::Mkv, Container::Mp4],
    }
}

#[test]
fn every_prefix_of_a_brand_or_stream_fixture_reads_clean_and_never_more_than_the_whole() {
    let positions = |name: &&str| (0..parallel::file_len(&fixture(name))).step_by(97);
    parallel::for_each_position(&families(), positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let extension = extension_of(name);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("in.{extension}"));
        std::fs::write(&path, &bytes).unwrap();
        let Ok((whole, damage)) = count_packets(&path) else {
            return;
        };
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        for &cut in piece.iter().rev() {
            file.set_len(cut as u64).unwrap();
            let (count, seen) =
                count_packets(&path).map_or((0, true), |(count, found)| (count, found > damage));
            assert_cut_is_seen(extension, &bytes, cut, seen);
            assert!(count <= whole, "{name}: {count} of {whole} at cut {cut}");
        }
    });
}

#[test]
fn a_prefix_that_converts_leaves_only_the_input_and_the_output() {
    let positions = |name: &&str| (0..parallel::file_len(&fixture(name))).step_by(997);
    parallel::for_each_position(&families(), positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        for &cut in piece {
            for target in targets(name) {
                let outcome = convert_bytes(&bytes[..cut], extension_of(name), target);
                assert_cut_outcome(&outcome, name, &bytes, cut);
            }
        }
    });
}

#[test]
fn a_byte_flipped_anywhere_reads_clean_in_a_brand_or_stream_fixture() {
    let positions = |name: &&str| (0..parallel::file_len(&fixture(name))).step_by(53);
    parallel::for_each_position(&families(), positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("in.{}", extension_of(name)));
        for &at in piece {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xFF;
            std::fs::File::create(&path)
                .unwrap()
                .write_all(&damaged)
                .unwrap();
            if let Ok(mut demuxer) = open_demuxer(&path, &VideoLimits::default()) {
                while let Ok(Some(_)) = demuxer.next_packet() {}
            }
        }
    });
}

#[test]
fn a_flipped_byte_converts_or_is_refused_cleanly_through_every_target() {
    let positions = |name: &&str| (0..parallel::file_len(&fixture(name))).step_by(211);
    parallel::for_each_position(&families(), positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        for &at in piece {
            for mask in [0x01, 0x80] {
                let mut damaged = bytes.clone();
                damaged[at] ^= mask;
                for target in targets(name) {
                    let outcome = convert_bytes(&damaged, extension_of(name), target);
                    assert_clean_outcome(&outcome, &format!("{name} byte {at} mask {mask:#x}"));
                }
            }
        }
    });
}

#[test]
fn a_brand_fixture_with_a_damaged_sample_table_is_refused_cleanly() {
    for name in BRAND_FIXTURES {
        for kind in [b"stts", b"stsc", b"stco", b"stsz", b"stsd"] {
            let mut bytes = std::fs::read(fixture(name)).unwrap();
            let Some(at) = bytes.windows(4).position(|w| w == kind) else {
                continue;
            };
            let count_at = at + 8;
            bytes[count_at..count_at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
            for target in targets(name) {
                let outcome = convert_bytes(&bytes, extension_of(name), target);
                assert_clean_outcome(&outcome, &format!("{name} {kind:?} count u32::MAX"));
            }
        }
    }
}

#[test]
fn a_brand_fixture_with_a_damaged_channel_count_is_refused() {
    let mut bytes = std::fs::read(fixture("phone-mpeg4-aac.3g2")).unwrap();
    let at = bytes.windows(4).position(|w| w == b"mp4a").unwrap() + 4 + 16;
    bytes[at..at + 2].copy_from_slice(&u16::MAX.to_be_bytes());
    for target in targets("x.3g2") {
        let outcome = convert_bytes(&bytes, "3g2", target);
        assert_refused_with(&outcome, "video-channel-limit", "3g2 channelcount");
    }
}

#[test]
fn a_transport_stream_cut_off_inside_a_packet_or_padded_with_garbage_is_clean() {
    let bytes = std::fs::read(fixture("ts-h264-aac-adts.ts")).unwrap();
    for cut in [1, 187, 188, 189, 376, 1000] {
        let left = bytes.len() - cut;
        let outcome = convert_bytes(&bytes[..left], "ts", Container::Mkv);
        assert_cut_outcome(&outcome, "short.ts", &bytes, left);
    }
    let mut padded = vec![0x47; 5000];
    padded.extend(&bytes);
    assert_clean_outcome(&convert_bytes(&padded, "ts", Container::Mkv), "sync bytes");
    let all_sync = vec![0x47; 188 * 64];
    assert_clean_outcome(&convert_bytes(&all_sync, "ts", Container::Mkv), "all sync");
}

#[test]
fn a_program_stream_with_lying_lengths_is_clean() {
    let bytes = std::fs::read(fixture("mpg-mpeg2-mp2.mpg")).unwrap();
    for pattern in [[0x00, 0x00, 0x01, 0xE0], [0x00, 0x00, 0x01, 0xC0]] {
        let Some(at) = bytes.windows(4).position(|w| w == pattern) else {
            continue;
        };
        for length in [0_u16, 1, 0xFFFF] {
            let mut damaged = bytes.clone();
            damaged[at + 4..at + 6].copy_from_slice(&length.to_be_bytes());
            for target in [Container::Mkv, Container::Mp4] {
                let outcome = convert_bytes(&damaged, "mpg", target);
                assert_clean_outcome(&outcome, &format!("PES length {length}"));
            }
        }
    }
}
