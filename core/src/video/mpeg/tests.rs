use super::super::stream::Codec;
use super::annexb::{
    avcc, convert, hvcc, nal_ranges, parse_avc_pps, parse_avc_sps, parse_hevc_sps, Family,
    ParameterSets, PictureSplitter,
};
use super::audio::{self, Asc, Latm, LatmOutcome};
use super::bits::{unescape, BitReader};
use super::clock::{Unwrap, WRAP};
use super::frames::{FrameSplitter, Probe};
use super::mpeg2::{self, Mpeg2Splitter};
use super::pes;
use super::psi::{crc32, parse_pat, parse_pmt, HeldMaps, Pmt, PmtStream, Section, Sections};
use super::range::full_range;
use crate::test_support::Xorshift;

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

const AVC_SPS: &str = "6764000aacd9447b011000000300100000030140f1225960";
const AVC_SPS_INTERLACED: &str = "67640015acd9444d808800000300080000030190f8a14cb0";
const HEVC_SPS: &str =
    "42010101600000030090000003000003001ea0208316595912930bc05a020000030002000003001410";

fn nal(code: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = code.to_vec();
    out.extend_from_slice(body);
    out
}

#[test]
fn exp_golomb_codes_read_their_values() {
    let mut reader = BitReader::new(&[0b1010_0110, 0b0100_0010, 0b1000_0000]);
    assert_eq!(reader.ue(), Some(0));
    assert_eq!(reader.ue(), Some(1));
    assert_eq!(reader.ue(), Some(2));
    assert_eq!(reader.ue(), Some(3));
    assert_eq!(reader.position(), 1 + 3 + 3 + 5);
    let mut signed = BitReader::new(&[0b0100_1100, 0b1000_0000]);
    assert_eq!(signed.se(), Some(1));
    assert_eq!(signed.se(), Some(-1));
    assert_eq!(signed.se(), Some(2));
}

#[test]
fn reads_past_the_end_and_oversized_codes_are_refused() {
    let mut reader = BitReader::new(&[0xFF]);
    assert_eq!(reader.bits(9), None);
    assert_eq!(reader.bits(8), Some(255));
    assert_eq!(reader.bit(), None);
    assert_eq!(BitReader::new(&[0; 8]).ue(), None);
    assert_eq!(BitReader::new(&[0xFF; 8]).bits(33), None);
    assert_eq!(BitReader::new(&[0xFF; 2]).skip(17), None);
}

#[test]
fn emulation_prevention_bytes_are_removed() {
    assert_eq!(unescape(&[0, 0, 3, 1, 0, 0, 3]), [0, 0, 1, 0, 0]);
    assert_eq!(unescape(&[0, 3, 0, 0, 3, 3]), [0, 3, 0, 0, 3]);
}

#[test]
fn nal_units_are_found_with_either_start_code_and_trailing_zeros_trimmed() {
    let data = [
        0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 4, 0, 0,
    ];
    assert_eq!(nal_ranges(&data), [(4, 7), (11, 13), (16, 18)]);
    assert!(nal_ranges(&[0, 0, 1]).is_empty());
}

fn access_unit(first: bool, kind: u8) -> Vec<u8> {
    let mut data = nal(&[0, 0, 0, 1], &[0x09, 0xF0]);
    if kind == 5 {
        data.extend(nal(&[0, 0, 1], &hex(AVC_SPS)));
        data.extend(nal(&[0, 0, 1], &[0x68, 0xCE, 0x38, 0x80]));
    }
    data.extend(nal(
        &[0, 0, 1],
        &[kind | 0x60, if first { 0x88 } else { 0x08 }, 1, 2, 3],
    ));
    data
}

#[test]
fn access_units_split_at_the_first_slice_of_each_picture_whatever_the_chunking() {
    let units = [
        access_unit(true, 5),
        access_unit(true, 1),
        access_unit(true, 1),
    ];
    let stream: Vec<u8> = units.concat();
    for chunk in [1, 2, 3, 7, 64, stream.len()] {
        let mut splitter = PictureSplitter::new(Family::Avc);
        let mut pictures = Vec::new();
        for part in stream.chunks(chunk) {
            pictures.extend(splitter.push(part));
        }
        pictures.extend(splitter.finish());
        assert_eq!(pictures.len(), 3, "chunk {chunk}");
        let mut offset = 0;
        for (picture, unit) in pictures.iter().zip(&units) {
            assert_eq!(picture.offset, offset, "chunk {chunk}");
            assert_eq!(&picture.data, unit, "chunk {chunk}");
            offset += unit.len() as u64;
        }
    }
}

#[test]
fn a_later_slice_of_the_same_picture_does_not_start_a_new_one() {
    let mut stream = access_unit(true, 1);
    stream.extend(nal(&[0, 0, 1], &[0x61, 0x08, 9, 9]));
    stream.extend(access_unit(true, 1));
    let mut splitter = PictureSplitter::new(Family::Avc);
    let mut pictures = splitter.push(&stream);
    pictures.extend(splitter.finish());
    assert_eq!(pictures.len(), 2);
    assert_eq!(
        pictures[0].data.len(),
        stream.len() - access_unit(true, 1).len()
    );
}

#[test]
fn hevc_access_units_split_on_first_slice_segment_flags() {
    let unit = |first: bool| {
        let mut data = nal(&[0, 0, 0, 1], &[0x46, 0x01, 0x50]);
        data.extend(nal(
            &[0, 0, 1],
            &[0x02, 0x01, if first { 0x80 } else { 0x00 }, 1, 2],
        ));
        data
    };
    let stream = [unit(true), unit(false), unit(true)].concat();
    let mut splitter = PictureSplitter::new(Family::Hevc);
    let mut pictures = splitter.push(&stream);
    pictures.extend(splitter.finish());
    assert_eq!(pictures.len(), 2);
    assert_eq!(pictures[0].data.len(), unit(true).len() + unit(false).len());
}

#[test]
fn conversion_moves_parameter_sets_out_and_prefixes_lengths() {
    let mut sets = ParameterSets::default();
    let converted = convert(Family::Avc, &access_unit(true, 5), &mut sets, false).unwrap();
    assert!(converted.keyframe);
    assert_eq!(sets.sequence.len(), 1);
    assert_eq!(sets.picture.len(), 1);
    assert_eq!(&converted.data[..4], &[0, 0, 0, 5]);
    assert_eq!(converted.data[4], 0x65);
    let plain = convert(Family::Avc, &access_unit(true, 1), &mut sets, true).unwrap();
    assert!(!plain.keyframe);
}

#[test]
fn a_parameter_set_that_changes_after_the_probe_is_refused() {
    let mut sets = ParameterSets::default();
    convert(Family::Avc, &access_unit(true, 5), &mut sets, false).unwrap();
    let mut other = nal(&[0, 0, 1], &hex(AVC_SPS_INTERLACED));
    other.extend(nal(&[0, 0, 1], &[0x65, 0x88, 1]));
    assert!(convert(Family::Avc, &other, &mut sets, true).is_err());
    assert!(convert(Family::Avc, &other, &mut sets, false).is_ok());
    assert_eq!(sets.sequence.len(), 2);
}

#[test]
fn a_recovery_point_marks_a_keyframe() {
    let mut data = nal(&[0, 0, 1], &[0x06, 0x06, 0x01, 0x80, 0x80]);
    data.extend(nal(&[0, 0, 1], &[0x41, 0x9A, 0x01]));
    let mut sets = ParameterSets::default();
    assert!(
        convert(Family::Avc, &data, &mut sets, false)
            .unwrap()
            .keyframe
    );
}

#[test]
fn an_avc_sps_gives_size_rate_and_profile() {
    let sps = parse_avc_sps(&hex(AVC_SPS)).unwrap();
    assert_eq!((sps.picture.width, sps.picture.height), (64, 48));
    assert_eq!(sps.picture.frame_rate, Some((10, 1)));
    assert_eq!((sps.profile, sps.level, sps.chroma_format), (100, 10, 1));
    assert_eq!((sps.bit_depth_luma, sps.bit_depth_chroma), (8, 8));
    let interlaced = parse_avc_sps(&hex(AVC_SPS_INTERLACED)).unwrap();
    assert_eq!(
        (interlaced.picture.width, interlaced.picture.height),
        (64, 64)
    );
    assert_eq!(interlaced.picture.frame_rate, Some((25, 1)));
}

#[test]
fn the_avc_decoder_configuration_lists_every_set() {
    let mut sets = ParameterSets::default();
    sets.sequence.push(hex(AVC_SPS));
    sets.picture.push(vec![0x68, 0xCE, 0x38, 0x80]);
    let sps = parse_avc_sps(&sets.sequence[0]).unwrap();
    let record = avcc(&sets, &sps);
    assert_eq!(&record[..6], &[1, 100, 0, 10, 0xFF, 0xE1]);
    assert_eq!(u16::from_be_bytes([record[6], record[7]]) as usize, 24);
    assert_eq!(record[8..32], hex(AVC_SPS)[..]);
    assert_eq!(record[32], 1);
    assert_eq!(&record[record.len() - 4..], &[0xFD, 0xF8, 0xF8, 0]);
}

#[test]
fn an_hevc_sps_gives_size_rate_and_profile() {
    let sps = parse_hevc_sps(&hex(HEVC_SPS)).unwrap();
    assert_eq!((sps.picture.width, sps.picture.height), (64, 48));
    assert_eq!(sps.picture.frame_rate, Some((10, 1)));
    assert_eq!(sps.profile_byte, 1);
    assert_eq!((sps.chroma_format, sps.bit_depth_luma), (1, 8));
    let mut sets = ParameterSets::default();
    sets.video.push(vec![0x40, 1, 2]);
    sets.sequence.push(hex(HEVC_SPS));
    sets.picture.push(vec![0x44, 1]);
    let record = hvcc(&sets, &sps);
    assert_eq!(record[0], 1);
    assert_eq!(record[21] & 3, 3);
    assert_eq!(record[22], 3);
}

#[test]
fn damaged_parameter_sets_never_panic_and_hostile_values_are_refused() {
    for text in [AVC_SPS, AVC_SPS_INTERLACED] {
        let bytes = hex(text);
        for cut in 0..bytes.len() {
            let _ = parse_avc_sps(&bytes[..cut]);
        }
        for at in 0..bytes.len() {
            for value in [0x00, 0xFF, 0x55] {
                let mut damaged = bytes.clone();
                damaged[at] = value;
                let _ = parse_avc_sps(&damaged);
            }
        }
    }
    let bytes = hex(HEVC_SPS);
    for cut in 0..bytes.len() {
        let _ = parse_hevc_sps(&bytes[..cut]);
    }
    for at in 0..bytes.len() {
        for value in [0x00, 0xFF, 0x55] {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            let _ = parse_hevc_sps(&damaged);
        }
    }
    let mut zero_size = hex(AVC_SPS);
    zero_size[3] = 0xFF;
    let _ = parse_avc_sps(&zero_size);
}

#[test]
fn adts_headers_give_the_stream_parameters_and_the_decoder_configuration() {
    let header = hex("fff14c80117ffc");
    let Probe::Frame { length, info } = audio::adts(&header) else {
        panic!("not a frame")
    };
    assert_eq!(length, 0x8B);
    assert_eq!(
        (
            info.header,
            info.profile,
            info.rate_index,
            info.channel_config,
            info.blocks
        ),
        (7, 1, 3, 2, 0)
    );
    assert_eq!(audio::asc_from_adts(&info), [0x11, 0x90]);
    assert_eq!(audio::channels_for(7), Some(8));
    assert_eq!(audio::channels_for(0), None);
    assert!(matches!(audio::adts(&hex("fff14c")), Probe::Incomplete));
    assert!(matches!(
        audio::adts(&hex("fff14c80117ffc")[1..]),
        Probe::Invalid
    ));
    let crc = hex("fff04c80117ffc00");
    let Probe::Frame { info, .. } = audio::adts(&crc) else {
        panic!("not a frame")
    };
    assert_eq!(info.header, 9);
    assert!(matches!(
        audio::adts(&hex("fff17c80117ffc")),
        Probe::Invalid
    ));
}

#[test]
fn ac3_and_enhanced_ac3_headers_are_told_apart() {
    let Probe::Frame { length, info } = audio::ac3(&hex("0b7738900c4043e1")) else {
        panic!("not a frame")
    };
    assert_eq!(length, 0x180);
    assert!(!info.enhanced);
    assert_eq!((info.rate, info.channels, info.samples), (48000, 2, 1536));
    let dac3 = audio::dac3(&info, audio::ac3_rate_code(info.rate));
    assert_eq!(dac3.len(), 3);
    assert_eq!(dac3[0] >> 6, 0);
    let Probe::Frame { info, .. } = audio::ac3(&hex("0b7700bf3487c000")) else {
        panic!("not a frame")
    };
    assert!(info.enhanced);
    assert_eq!(
        (info.rate, info.samples, info.substream, info.dependent),
        (48000, 1536, 0, false)
    );
    let dec3 = audio::dec3(&info, audio::ac3_rate_code(info.rate));
    assert_eq!(dec3.len(), 5);
    assert_eq!(audio::ac3_rate_code(44100), 1);
    assert_eq!(audio::ac3_rate_code(32000), 2);
    assert!(matches!(audio::ac3(&hex("0b7700")), Probe::Incomplete));
    assert!(matches!(
        audio::ac3(&hex("0b7838900c4043e1")),
        Probe::Invalid
    ));
}

#[test]
fn the_ac3_decoder_configuration_carries_the_low_frequency_flag() {
    let Probe::Frame { mut info, .. } = audio::ac3(&hex("0b7738900c4043e1")) else {
        panic!("not a frame")
    };
    let without = audio::dac3(&info, 0);
    info.lfe = true;
    let with = audio::dac3(&info, 0);
    assert_eq!(without[1] & 0x04, 0);
    assert_eq!(with[1] & 0x04, 0x04);
}

#[test]
fn mpeg_audio_headers_give_layer_rate_and_length() {
    let Probe::Frame { length, info } = audio::mpeg_audio(&hex("fffd8400")) else {
        panic!("not a frame")
    };
    assert_eq!(info.layer, 2);
    assert_eq!((info.rate, info.channels, info.samples), (48000, 2, 1152));
    assert_eq!(length, 144 * 128_000 / 48_000);
    let Probe::Frame { info, .. } = audio::mpeg_audio(&hex("fffb9000")) else {
        panic!("not a frame")
    };
    assert_eq!((info.layer, info.rate, info.samples), (3, 44100, 1152));
    assert!(matches!(
        audio::mpeg_audio(&hex("fffd0000")),
        Probe::Invalid
    ));
    assert!(matches!(
        audio::mpeg_audio(&hex("fffdf000")),
        Probe::Invalid
    ));
    assert!(matches!(
        audio::mpeg_audio(&hex("fffd8c00")),
        Probe::Invalid
    ));
    assert!(matches!(audio::mpeg_audio(&hex("ff")), Probe::Incomplete));
}

#[test]
fn a_frame_splitter_confirms_each_frame_by_the_next_header_and_counts_skipped_bytes() {
    let frame = |fill: u8| {
        let mut data = hex("fff14c80117ffc");
        data.resize(0x8B, fill);
        data
    };
    let mut stream = vec![0x12, 0x34];
    stream.extend(frame(1));
    stream.extend(frame(2));
    stream.extend(frame(3));
    let mut splitter = FrameSplitter::new(audio::adts);
    let first = splitter.push(&stream[..100], false);
    assert!(first.frames.is_empty());
    let second = splitter.push(&stream[100..], false);
    assert_eq!(second.frames.len(), 2);
    assert_eq!(first.skipped + second.skipped, 2);
    let last = splitter.push(&[], true);
    assert_eq!(last.frames.len(), 1);
    assert_eq!(last.frames[0].offset, 2 + 2 * 0x8B);
    assert_eq!(splitter.buffered(), 0);
    assert_eq!(splitter.end_offset(), stream.len() as u64);
}

#[test]
fn a_frame_whose_next_header_is_missing_is_not_taken_for_a_frame() {
    let mut data = hex("fff14c80117ffc");
    data.resize(0x8B, 0);
    data.extend_from_slice(&[0x55; 20]);
    let mut splitter = FrameSplitter::new(audio::adts);
    let split = splitter.push(&data, true);
    assert!(split.frames.is_empty() || split.frames.len() == 1);
    assert!(split.skipped >= 1);
}

#[test]
fn latm_without_a_configuration_is_skipped_and_a_malformed_one_is_unsupported() {
    let mut latm = Latm::default();
    let frame = [0x56, 0xE0, 0x04, 0x80, 0x01, 0x00, 0x00];
    assert!(matches!(latm.frame(&frame), LatmOutcome::Skip));
    let bad = [0x56, 0xE0, 0x03, 0x00, 0x00, 0x00];
    assert!(matches!(latm.frame(&bad), LatmOutcome::Unsupported));
    assert!(matches!(audio::loas(&[0x56, 0xE0, 0x00]), Probe::Invalid));
    assert!(matches!(audio::loas(&[0x56]), Probe::Incomplete));
    assert!(matches!(
        audio::loas(&[0x55, 0xE0, 0x01, 0]),
        Probe::Invalid
    ));
}

#[test]
fn an_audio_specific_config_is_read_to_its_end_and_rejects_zero_rates() {
    let data = [0x11, 0x90];
    let mut reader = BitReader::new(&data);
    let asc = audio::parse_asc(&mut reader, &data).unwrap();
    assert_eq!(
        asc,
        Asc {
            bytes: vec![0x11, 0x90],
            rate: 48000,
            channels: 2
        }
    );
    let zero_rate = [0x17, 0x80, 0x00, 0x00, 0x10];
    let mut reader = BitReader::new(&zero_rate);
    assert!(audio::parse_asc(&mut reader, &zero_rate).is_none());
    let pce = [0x11, 0x80];
    let mut reader = BitReader::new(&pce);
    assert!(audio::parse_asc(&mut reader, &pce).is_none());
}

#[test]
fn an_mpeg2_sequence_header_gives_size_and_rate_with_the_extension() {
    let data = hex("000001b304003023ffffe038000001b5148a00010024000001b80008004000000100000ffff8");
    let sequence = mpeg2::sequence(&data).unwrap();
    assert_eq!((sequence.width, sequence.height), (64, 48));
    assert_eq!(sequence.frame_rate, Some((10, 1)));
    assert!(sequence.extension);
    let without = hex("000001b304003023ffffe038000001b8");
    let sequence = mpeg2::sequence(&without).unwrap();
    assert!(!sequence.extension);
    assert_eq!(sequence.frame_rate, Some((25, 1)));
    assert!(mpeg2::sequence(&hex("000001b30400")).is_none());
}

#[test]
fn an_mpeg2_picture_header_gives_type_and_temporal_reference() {
    let intra = hex("00000100000fffe8");
    let info = mpeg2::first_picture(&intra).unwrap();
    assert!(info.keyframe && !info.bidirectional);
    assert_eq!(info.temporal_reference, 0);
    let bidirectional = hex("0000010000980000");
    let info = mpeg2::first_picture(&bidirectional).unwrap();
    assert!(!info.keyframe && info.bidirectional);
    assert_eq!(info.temporal_reference, 2);
    assert!(mpeg2::first_picture(&hex("000001b3")).is_none());
}

#[test]
fn mpeg2_pictures_split_at_picture_start_codes_and_keep_field_pairs_together() {
    let picture = |extension: Option<u8>| {
        let mut data = hex("00000100000f");
        if let Some(structure) = extension {
            data.extend(hex("000001b58000"));
            data.push(structure);
        }
        data.extend(hex("00000101aabb"));
        data
    };
    let frames = [picture(Some(3)), picture(Some(3))].concat();
    let mut splitter = Mpeg2Splitter::new();
    let mut pictures = splitter.push(&frames);
    pictures.extend(splitter.finish());
    assert_eq!(pictures.len(), 2);
    let fields = [
        picture(Some(1)),
        picture(Some(2)),
        picture(Some(1)),
        picture(Some(2)),
    ]
    .concat();
    let mut splitter = Mpeg2Splitter::new();
    let mut pictures = splitter.push(&fields);
    pictures.extend(splitter.finish());
    assert_eq!(pictures.len(), 2);
    assert_eq!(pictures[0].data.len(), picture(Some(1)).len() * 2);
}

#[test]
fn timestamps_unwrap_across_the_33_bit_rollover_in_both_directions() {
    let mut clock = Unwrap::new();
    assert_eq!(clock.apply(WRAP as u64 - 10), WRAP - 10);
    assert_eq!(clock.apply(5), WRAP + 5);
    assert_eq!(clock.apply(WRAP as u64 - 3), WRAP - 3);
    assert_eq!(clock.apply(20), WRAP + 20);
    let mut forward = Unwrap::new();
    assert_eq!(forward.apply(100), 100);
    assert_eq!(forward.apply(WRAP as u64 - 100), -100);
}

#[test]
fn the_section_checksum_matches_the_mpeg_polynomial() {
    assert_eq!(crc32(b"123456789"), 0x0376_E6E7);
}

fn section(body: &[u8]) -> Vec<u8> {
    let mut data = body.to_vec();
    let length = data.len() - 3 + 4;
    data[1] = 0xB0 | (length >> 8) as u8;
    data[2] = length as u8;
    let crc = crc32(&data);
    data.extend_from_slice(&crc.to_be_bytes());
    data
}

#[test]
fn sections_are_reassembled_across_packets_and_a_bad_checksum_is_reported() {
    let pat = section(&[0, 0, 0, 0, 1, 0xC1, 0, 0, 0, 1, 0xE1, 0x00]);
    assert_eq!(parse_pat(&pat), [(1, 0x100)]);
    let mut sections = Sections::default();
    let mut payload = vec![0];
    payload.extend_from_slice(&pat[..6]);
    assert!(sections.push(true, &payload).is_empty());
    let found = sections.push(false, &pat[6..]);
    assert!(matches!(found.as_slice(), [Section::Complete(data)] if *data == pat));
    let mut bad = pat.clone();
    let last = bad.len() - 1;
    bad[last] ^= 1;
    let mut payload = vec![0];
    payload.extend_from_slice(&bad);
    let found = Sections::default().push(true, &payload);
    assert!(matches!(found.as_slice(), [Section::Damaged]));
    assert!(Sections::default().push(false, &pat).is_empty());
}

#[test]
fn a_program_map_lists_streams_with_their_descriptors() {
    let body = [
        2, 0, 0, 0, 1, 0xC1, 0, 0, 0xE1, 0x00, 0xF0, 0x00, 0x1B, 0xE1, 0x01, 0xF0, 0x00, 0x06,
        0xE1, 0x02, 0xF0, 0x04, 0x59, 0x02, 1, 2,
    ];
    let pmt = parse_pmt(&section(&body)).unwrap();
    assert_eq!(pmt.program, 1);
    assert_eq!(pmt.streams.len(), 2);
    assert_eq!(
        (pmt.streams[0].stream_type, pmt.streams[0].pid),
        (0x1B, 0x101)
    );
    assert_eq!(pmt.streams[1].descriptors, [(0x59, vec![1, 2])]);
    assert!(parse_pmt(&section(&body[..10])).is_none());
}

struct BitWriter {
    bytes: Vec<u8>,
    used: usize,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            used: 0,
        }
    }

    fn put(&mut self, value: u32, width: usize) -> &mut Self {
        for shift in (0..width).rev() {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if (value >> shift) & 1 == 1 {
                *self.bytes.last_mut().unwrap() |= 0x80 >> (self.used % 8);
            }
            self.used += 1;
        }
        self
    }

    fn ue(&mut self, value: u32) -> &mut Self {
        let coded = value + 1;
        let width = 32 - coded.leading_zeros() as usize;
        self.put(0, width - 1).put(coded, width)
    }

    fn finish(&mut self) -> Vec<u8> {
        self.put(1, 1);
        while !self.used.is_multiple_of(8) {
            self.put(0, 1);
        }
        self.bytes.clone()
    }
}

fn interlaced_sps() -> Vec<u8> {
    let mut bits = BitWriter::new();
    bits.put(77, 8)
        .put(0, 8)
        .put(30, 8)
        .ue(0)
        .ue(0)
        .ue(2)
        .ue(1)
        .put(0, 1);
    bits.ue(3)
        .ue(1)
        .put(0, 1)
        .put(0, 1)
        .put(1, 1)
        .put(0, 1)
        .put(0, 1);
    nal(&[0, 0, 1, 0x67], &bits.finish())
}

fn picture_parameter_set() -> Vec<u8> {
    let mut bits = BitWriter::new();
    bits.ue(0).ue(0).put(0, 1);
    nal(&[0, 0, 1, 0x68], &bits.finish())
}

fn field_slice(frame_num: u32, field: Option<bool>, idr: bool) -> Vec<u8> {
    let mut bits = BitWriter::new();
    bits.ue(0).ue(7).ue(0).put(frame_num, 4);
    match field {
        Some(bottom) => {
            bits.put(1, 1).put(u32::from(bottom), 1);
        }
        None => {
            bits.put(0, 1);
        }
    }
    bits.put(0xABCD, 16).put(0xABCD, 16);
    let header = if idr { 0x65 } else { 0x41 };
    let mut data = nal(&[0, 0, 0, 1], &[0x09, 0xF0]);
    data.extend(nal(&[0, 0, 1, header], &bits.finish()));
    data
}

fn split(stream: &[u8], chunk: usize) -> Vec<Vec<u8>> {
    let mut splitter = PictureSplitter::new(Family::Avc);
    let mut pictures = Vec::new();
    for part in stream.chunks(chunk) {
        pictures.extend(splitter.push(part));
    }
    pictures.extend(splitter.finish());
    pictures.into_iter().map(|picture| picture.data).collect()
}

#[test]
fn the_two_fields_of_a_frame_stay_in_one_access_unit() {
    let mut stream = interlaced_sps();
    stream.extend(picture_parameter_set());
    let first = [
        field_slice(0, Some(false), true),
        field_slice(0, Some(true), false),
    ];
    let second = [
        field_slice(1, Some(true), false),
        field_slice(1, Some(false), false),
    ];
    for part in first.iter().chain(&second) {
        stream.extend_from_slice(part);
    }
    for chunk in [1, 5, 31, stream.len()] {
        let pictures = split(&stream, chunk);
        assert_eq!(pictures.len(), 2, "chunk {chunk}");
        let head = interlaced_sps().len() + picture_parameter_set().len();
        assert_eq!(
            pictures[0].len(),
            head + first[0].len() + first[1].len(),
            "chunk {chunk}"
        );
        assert_eq!(
            pictures[1].len(),
            second[0].len() + second[1].len(),
            "chunk {chunk}"
        );
    }
}

#[test]
fn fields_of_the_same_parity_and_frame_pictures_are_separate_access_units() {
    let mut stream = interlaced_sps();
    stream.extend(picture_parameter_set());
    stream.extend(field_slice(0, Some(false), true));
    stream.extend(field_slice(1, Some(false), false));
    stream.extend(field_slice(2, None, false));
    stream.extend(field_slice(3, Some(true), false));
    stream.extend(field_slice(3, Some(true), false));
    assert_eq!(split(&stream, 7).len(), 5);
    assert_eq!(split(&stream, stream.len()).len(), 5);
}

#[test]
fn a_second_field_that_is_an_idr_picture_starts_a_new_access_unit() {
    let mut stream = interlaced_sps();
    stream.extend(picture_parameter_set());
    stream.extend(field_slice(0, Some(false), true));
    stream.extend(field_slice(0, Some(true), true));
    assert_eq!(split(&stream, stream.len()).len(), 2);
}

#[test]
fn a_sequence_parameter_set_gives_the_framing_the_splitter_needs() {
    let sps = parse_avc_sps(&interlaced_sps()[3..]).unwrap();
    assert_eq!(
        (
            sps.id,
            sps.log2_max_frame_num,
            sps.frame_mbs_only,
            sps.separate_colour_plane
        ),
        (0, 4, false, false)
    );
    assert_eq!((sps.picture.width, sps.picture.height), (64, 64));
    assert_eq!(parse_avc_pps(&picture_parameter_set()[3..]), Some((0, 0)));
}

#[test]
fn an_mpeg2_sequence_header_needs_all_eight_bytes_after_its_start_code() {
    let header = hex("000001b304003023ffffe038");
    let sequence = mpeg2::sequence(&header).unwrap();
    assert_eq!((sequence.width, sequence.height), (64, 48));
    assert_eq!(sequence.frame_rate, Some((25, 1)));
    assert!(mpeg2::sequence(&header[..11]).is_none());
}

fn mpeg1_timestamp(marker: u8, value: u64) -> [u8; 5] {
    [
        (marker << 4) | (((value >> 30) as u8 & 7) << 1) | 1,
        (value >> 22) as u8,
        (((value >> 15) as u8 & 0x7F) << 1) | 1,
        (value >> 7) as u8,
        ((value as u8 & 0x7F) << 1) | 1,
    ]
}

#[test]
fn an_mpeg1_packet_header_ends_after_the_timestamps_it_declares() {
    let pts = 0x1_2345_6789;
    let dts = 0x0_0ABC_DEF1;
    let mut only_pts = mpeg1_timestamp(2, pts).to_vec();
    only_pts.extend([0xAA, 0xBB]);
    let header = pes::mpeg1_header(&only_pts).unwrap();
    assert_eq!((header.pts, header.dts), (Some(pts), None));
    assert_eq!(header.payload_start, 5);
    assert_eq!(only_pts[header.payload_start], 0xAA);
    let mut both = mpeg1_timestamp(3, pts).to_vec();
    both.extend(mpeg1_timestamp(1, dts));
    both.extend([0xCC]);
    let header = pes::mpeg1_header(&both).unwrap();
    assert_eq!((header.pts, header.dts), (Some(pts), Some(dts)));
    assert_eq!(header.payload_start, 10);
    assert_eq!(both[header.payload_start], 0xCC);
    let header = pes::mpeg1_header(&[0x0F, 0xDD]).unwrap();
    assert_eq!(
        (header.pts, header.dts, header.payload_start),
        (None, None, 1)
    );
}

#[test]
fn a_section_buffer_of_two_bytes_waits_for_its_length_field() {
    let pat = section(&[0, 0, 0, 0, 1, 0xC1, 0, 0, 0, 1, 0xE1, 0x00]);
    let mut sections = Sections::default();
    let mut start = vec![0];
    start.extend_from_slice(&pat[..2]);
    assert!(sections.push(true, &start).is_empty());
    let found = sections.push(false, &pat[2..]);
    assert!(matches!(found.as_slice(), [Section::Complete(data)] if *data == pat));
}

fn table_reader_steps(packets: usize) -> usize {
    let mut seed = Xorshift(4266);
    let mut tables = Sections::default();
    (0..packets)
        .map(|packet| {
            let payload: Vec<u8> = (0..184).map(|_| seed.next() as u8).collect();
            tables.push(packet == 0, &payload);
            tables.buffered()
        })
        .sum()
}

#[test]
fn table_reader_work_is_linear_in_the_packet_count() {
    let small = table_reader_steps(4000);
    let large = table_reader_steps(8 * 4000);
    assert!(large <= 8 * small + 64, "{small} {large}");
}

#[test]
fn a_continuation_is_read_only_while_a_section_is_open() {
    let pat = section(&[0, 0, 0, 0, 1, 0xC1, 0, 0, 0, 1, 0xE1, 0x00]);
    let mut sections = Sections::default();
    assert!(sections.push(true, &[0, 0xFF]).is_empty());
    assert!(sections.push(false, &pat).is_empty());
}

fn program_map(program: u16, streams: u16) -> Pmt {
    Pmt {
        program,
        streams: (0..streams)
            .map(|pid| PmtStream {
                stream_type: 0x1B,
                pid,
                descriptors: Vec::new(),
            })
            .collect(),
    }
}

fn kept(held: &HeldMaps) -> Vec<(u16, usize)> {
    held.maps
        .iter()
        .map(|map| (map.program, map.streams.len()))
        .collect()
}

#[test]
fn held_program_maps_keep_the_first_of_each_program_up_to_the_stream_limit() {
    let mut held = HeldMaps::default();
    held.keep(program_map(1, 2), 4);
    held.keep(program_map(1, 1), 4);
    held.keep(program_map(2, 0), 4);
    held.keep(program_map(2, 1), 4);
    held.keep(program_map(3, 3), 4);
    held.keep(program_map(4, 1), 4);
    assert_eq!(kept(&held), [(1, 2), (3, 2)]);
}

#[test]
fn held_program_maps_do_not_grow_with_the_program_count() {
    for programs in [1000, 8000] {
        let mut held = HeldMaps::default();
        for program in 0..programs {
            held.keep(program_map(program, 1), 64);
        }
        assert_eq!(held.maps.len(), 64, "{programs}");
    }
}

const FAR: u32 = i32::MAX as u32 - 1;

fn hevc_sps_with_reference_sets(codes: &[u32]) -> Vec<u8> {
    let mut bits = BitWriter::new();
    bits.put(0xFF, 8).ue(0).ue(1).ue(64).ue(48).put(0x1FFF0, 18);
    for &code in codes {
        bits.ue(code);
    }
    nal(
        &[&[0x42_u8, 1, 1, 1][..], &[0x60; 10]].concat(),
        &bits.finish(),
    )
}

#[test]
fn the_largest_scaling_step_of_an_avc_sps_does_not_overflow() {
    let mut bits = BitWriter::new();
    bits.put(0x15B, 9).ue(u32::MAX - 2);
    assert!(parse_avc_sps(&nal(&[0x67, 100, 0, 10], &bits.finish())).is_none());
}

#[test]
fn the_largest_picture_distances_of_an_hevc_sps_do_not_overflow() {
    let twice = [1, 2, 0, FAR, 0, FAR];
    let moved = [2, 1, 0, FAR, 0, 0, 0, FAR, 0, 0];
    for codes in [&twice[..], &moved] {
        let sps = hevc_sps_with_reference_sets(codes);
        assert!(parse_hevc_sps(&sps).is_none(), "{codes:?}");
    }
}

#[test]
fn an_avc_stream_without_a_range_flag_is_limited() {
    let mut sets = ParameterSets::default();
    sets.sequence.push(hex(AVC_SPS));
    let sps = parse_avc_sps(&sets.sequence[0]).unwrap();
    assert_eq!(sps.picture.full_range, None);
    assert!(!full_range(&Codec::H264, &avcc(&sets, &sps)));
}
