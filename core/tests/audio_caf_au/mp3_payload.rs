use iqleb_core::OutputFormat;

use super::caf_codecs::vlq;
use super::inputs::WRITERS;
use super::support::*;

pub const FRAME_SAMPLES: usize = 1152;
const STEREO_RATE: u32 = 44_100;

const PAIRS: [(&str, &str); 3] = [
    ("mp3-stereo.caf", "cbr_stereo.mp3"),
    ("mp3-mono22k.caf", "mono_22k.mp3"),
    ("mp3-untagged.caf", "no_xing.mp3"),
];

pub fn audio_frames() -> Vec<Vec<u8>> {
    let bytes = mp3_fixture("cbr_stereo.mp3");
    let mut at = 0;
    let mut frames = Vec::new();
    while at + 4 <= bytes.len() && bytes[at] == 0xFF {
        let length = 144_000 * 128 / 44_100 + usize::from(bytes[at + 2] >> 1 & 1);
        frames.push(bytes[at..at + length].to_vec());
        at += length;
    }
    frames.remove(0);
    frames
}

pub fn packets(count: usize) -> Vec<Vec<u8>> {
    audio_frames().into_iter().cycle().take(count).collect()
}

pub fn desc(frames_per_packet: u32, bytes_per_packet: u32, channels: u32, rate: u32) -> Vec<u8> {
    caf_desc(
        f64::from(rate),
        b".mp3",
        0,
        bytes_per_packet,
        frames_per_packet,
        channels,
        0,
    )
}

pub fn stereo_desc() -> Vec<u8> {
    desc(FRAME_SAMPLES as u32, 0, 2, STEREO_RATE)
}

pub fn table(count: i64, valid: i64, priming: i32, remainder: i32, sizes: &[u8]) -> Vec<u8> {
    let mut body = count.to_be_bytes().to_vec();
    body.extend(valid.to_be_bytes());
    body.extend(priming.to_be_bytes());
    body.extend(remainder.to_be_bytes());
    body.extend(sizes);
    body
}

pub fn sizes_of(packets: &[Vec<u8>]) -> Vec<u8> {
    packets
        .iter()
        .flat_map(|packet| vlq(packet.len() as u32))
        .collect()
}

pub fn file(desc: &[u8], pakt: &[u8], payload: &[u8]) -> Vec<u8> {
    caf_file(&[
        caf_chunk(b"desc", desc),
        caf_chunk(b"pakt", pakt),
        caf_data(payload),
    ])
}

pub fn with_table(count: usize, valid: i64, priming: i32, remainder: i32) -> Vec<u8> {
    let packets = packets(count);
    file(
        &stereo_desc(),
        &table(count as i64, valid, priming, remainder, &sizes_of(&packets)),
        &packets.concat(),
    )
}

pub fn caf_mp3(frames: usize) -> Vec<u8> {
    let count = frames.div_ceil(FRAME_SAMPLES);
    with_table(
        count,
        frames as i64,
        0,
        (count * FRAME_SAMPLES - frames) as i32,
    )
}

fn wav_of(bytes: &[u8], extension_in: &str) -> WavParts {
    to_wav(bytes, extension_in).unwrap()
}

#[test]
fn an_mp3_payload_decodes_to_the_samples_of_the_mp3_it_was_cut_from() {
    for (caf, mp3) in PAIRS {
        let wrapped = wav_of(&std::fs::read(fixture(caf)).unwrap(), "caf");
        let direct = wav_of(&mp3_fixture(mp3), "mp3");
        assert_eq!(
            (wrapped.rate, wrapped.channels, wrapped.bits),
            (direct.rate, direct.channels, direct.bits),
            "{caf}"
        );
        assert!(!direct.data.is_empty(), "{caf}");
        assert_eq!(wrapped.data, direct.data, "{caf}");
    }
}

#[test]
fn an_mp3_payload_converts_to_every_writer() {
    for to in WRITERS {
        if to == OutputFormat::Caf {
            continue;
        }
        let bytes = std::fs::read(fixture("mp3-stereo.caf")).unwrap();
        assert!(convert_bytes(&bytes, "caf", to).result.is_ok(), "{to:?}");
    }
}

#[test]
fn a_caf_to_caf_conversion_of_an_mp3_payload_writes_the_decoded_samples() {
    let bytes = std::fs::read(fixture("mp3-stereo.caf")).unwrap();
    let expected = wav_of(&bytes, "caf");
    let caf = convert_to(&bytes, "caf", OutputFormat::Caf).unwrap();
    assert_eq!(wav_of(&caf, "caf").data, expected.data);
}

#[test]
fn an_mp3_whose_tag_counts_no_frames_reports_the_bitrate_of_its_frames() {
    use iqleb_core::audio::{open_mp3, PcmDecoder};

    let mut bytes = mp3_fixture("cbr_stereo.mp3");
    let tag = position_of(&bytes, b"Info");
    bytes[tag + 8..tag + 12].fill(0);
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "in.mp3", &bytes);
    assert_eq!(open_mp3(&path).unwrap().info().bitrate_bps, Some(128_000));
}

#[test]
fn an_mp3_payload_reports_the_average_bitrate_of_its_packets() {
    use iqleb_core::audio::{open_decoder, PcmDecoder};
    use iqleb_core::InputFormat;

    let packets = packets(6);
    let bytes: usize = packets.iter().map(Vec::len).sum();
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "in.caf", &with_table(6, 0, 0, 0));
    let decoder = open_decoder(InputFormat::Caf, &path).unwrap();
    let expected = bytes * 8 * 44_100 / (6 * FRAME_SAMPLES);
    assert_eq!(decoder.info().bitrate_bps, Some(expected as u32));
}

#[test]
fn an_mp3_whose_tag_counts_frames_and_bytes_reports_their_average_bitrate() {
    use iqleb_core::audio::{open_mp3, PcmDecoder};

    let bytes = mp3_fixture("vbr_tagged.mp3");
    let tag = position_of(&bytes, b"Xing");
    let field = |at: usize| u32::from_be_bytes(bytes[tag + at..tag + at + 4].try_into().unwrap());
    assert_eq!(field(4) & 3, 3);
    let (frames, size) = (u64::from(field(8)), u64::from(field(12)));
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "in.mp3", &bytes);
    let decoder = open_mp3(&path).unwrap();
    let rate = u64::from(decoder.info().spec.sample_rate);
    let samples = if rate >= 32_000 { 1_152 } else { 576 };
    let expected = size * 8 * rate / (frames * samples);
    assert_eq!(decoder.info().bitrate_bps, Some(expected as u32));
}
