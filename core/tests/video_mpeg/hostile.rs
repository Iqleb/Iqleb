use iqleb_core::video::{Container, VideoLimits, VideoOptions};
use iqleb_core::ConversionCancellation;

use super::support::*;
use super::ts_edit::Ts;
use crate::common::cut_file::assert_cut_is_seen;
use crate::common::parallel;

struct Noise(u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bytes(&mut self, count: usize) -> Vec<u8> {
        (0..count).map(|_| self.next() as u8).collect()
    }
}

fn read_fully(bytes: &[u8], name: &str) -> Result<usize, String> {
    read_bytes(bytes, name)
        .map(|read| read.packets.len())
        .map_err(|error| error.to_string())
}

#[test]
fn truncated_files_fail_cleanly_at_every_cut() {
    let positions = |name: &&str| {
        let len = parallel::file_len(&fixture(name));
        (0..len).step_by(len / 70 + 1)
    };
    parallel::for_each_position(&all_fixtures(), positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let whole = read_bytes(&bytes, name).unwrap();
        for &cut in piece {
            let (packets, seen) = read_bytes(&bytes[..cut], name).map_or((0, true), |read| {
                (
                    read.packets.len(),
                    read.damage.total() > whole.damage.total(),
                )
            });
            assert_cut_is_seen(name.rsplit_once('.').unwrap().1, &bytes, cut, seen);
            assert!(packets <= whole.packets.len(), "{name} cut at {cut}");
        }
    });
}

#[test]
fn corrupted_bytes_never_panic_a_reader() {
    let positions = |name: &&str| {
        let len = parallel::file_len(&fixture(name));
        (0..len).step_by(len / 90 + 1)
    };
    parallel::for_each_position(&all_fixtures(), positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        for &at in piece {
            for value in [0x00, 0xFF, 0x47] {
                let mut damaged = bytes.clone();
                damaged[at] = value;
                let _ = read_fully(&damaged, name);
            }
        }
    });
}

#[test]
fn a_header_flip_in_every_packet_of_a_transport_stream_is_survived() {
    let bytes = std::fs::read(fixture("ts-h264-aac-adts.ts")).unwrap();
    let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
    for round in 0..20 {
        let mut ts = Ts::parse(&bytes);
        for index in 0..ts.units.len() {
            if noise.next().is_multiple_of(7) {
                let at = (noise.next() % 4) as usize;
                let value = noise.next() as u8;
                ts.packet_mut(index)[at] = value;
            }
        }
        let _ = read_fully(&ts.bytes(), &format!("flip{round}.ts"));
    }
}

#[test]
fn random_bytes_with_a_valid_sync_pattern_stay_within_limits() {
    let mut noise = Noise(0x2545_F491_4F6C_DD1D);
    for round in 0..12 {
        let mut bytes = Vec::new();
        for _ in 0..3000 {
            let mut packet = noise.bytes(188);
            packet[0] = 0x47;
            if noise.next().is_multiple_of(5) {
                packet[1] &= 0x1F;
                packet[2] = 0;
            }
            bytes.extend(packet);
        }
        let _ = read_fully(&bytes, &format!("noise{round}.ts"));
    }
}

#[test]
fn random_program_streams_stay_within_limits() {
    let mut noise = Noise(0xD1B5_4A32_D192_ED03);
    for round in 0..12 {
        let mut bytes = vec![0, 0, 1, 0xBA, 0x44, 0, 4, 0, 4, 1, 0, 0x89, 0xC3, 0xF8];
        for _ in 0..400 {
            let id = [0xE0, 0xC0, 0xBD, 0xBC, 0xBB, 0xBF][(noise.next() % 6) as usize];
            let length = (noise.next() % 300) as usize;
            bytes.extend_from_slice(&[0, 0, 1, id]);
            bytes.extend_from_slice(&(length as u16).to_be_bytes());
            bytes.extend(noise.bytes(length));
        }
        let _ = read_fully(&bytes, &format!("noise{round}.mpg"));
    }
}

#[test]
fn a_hostile_stream_never_leaves_an_output_behind() {
    let mut noise = Noise(7);
    let mut bytes = std::fs::read(fixture("ts-mpeg2-mp2.ts")).unwrap();
    let cut = bytes.len() / 2;
    bytes[cut..cut + 2000].copy_from_slice(&noise.bytes(2000));
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("hostile.ts");
    std::fs::write(&input, &bytes).unwrap();
    let remuxed = remux_with(
        &input,
        Container::Mp4,
        &VideoLimits::default(),
        &VideoOptions {
            fail_on_loss: true,
            ..VideoOptions::default()
        },
        &ConversionCancellation::new(),
    );
    assert!(remuxed.result.is_err());
    assert!(!remuxed.output.exists());
}

#[test]
fn a_misnamed_file_is_read_by_the_reader_its_bytes_call_for() {
    let bytes = std::fs::read(fixture("ts-h264-aac-adts.ts")).unwrap();
    let read = read_bytes(&bytes, "clip.mp4").unwrap();
    assert_eq!(read.info.container, "mpeg-ts");
    let bytes = std::fs::read(fixture("vob-mpeg2-ac3.vob")).unwrap();
    let read = read_bytes(&bytes, "clip.mkv").unwrap();
    assert_eq!(read.info.container, "mpeg-ps");
}

#[test]
fn repeated_sequence_extensions_do_not_overflow_the_frame_rate() {
    let mut payload = vec![
        0, 0, 1, 0xB3, 0x04, 0x00, 0x30, 0x23, 0xFF, 0xFF, 0xE0, 0x38,
    ];
    for _ in 0..40 {
        payload.extend_from_slice(&[0, 0, 1, 0xB5, 0x14, 0, 0, 0, 0, 0xFF]);
    }
    payload.extend_from_slice(&[
        0, 0, 1, 0x00, 0, 0x0F, 0xFF, 0xF8, 0, 0, 1, 0x01, 0xAA, 0xBB,
    ]);
    let mut bytes = vec![
        0, 0, 1, 0xBA, 0x44, 0x00, 0x04, 0x00, 0x04, 0x01, 0x43, 0x37, 0x12, 0xA1, 0x9B, 0xC5,
        0x04, 0xE1, 0x7F, 0x8B, 0xF8,
    ];
    let header = [
        0x80, 0xC1, 0x0E, 0x31, 0x00, 0x03, 0xA5, 0xE1, 0x11, 0x00, 0x03, 0x5F, 0x91, 0x10, 0x60,
        0xE6, 0xFF,
    ];
    let length = (header.len() + payload.len()) as u16;
    bytes.extend_from_slice(&[0, 0, 1, 0xE0]);
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&payload);
    bytes.extend_from_slice(&[0, 0, 1, 0xB9]);
    let _ = read_fully(&bytes, "stream.mpg");
}
