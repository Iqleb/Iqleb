use iqleb_core::audio::{
    convert_audio, open_m4a, AudioLimits, AudioOptions, AudioRequest, WavEncoder,
};
use iqleb_core::{ConversionCancellation, OnExisting, OutputFormat};

use super::support::*;
use crate::common::parallel;

fn small() -> Vec<u8> {
    let (alac, frames) = stereo(40);
    let mut file = M4a::new(
        Alac {
            frame_length: 16,
            ..alac
        },
        &frames,
    );
    file.per_chunk = 2;
    file.build()
}

fn with_packet(alac: Alac, packet: Vec<u8>, frames: u32) -> Vec<u8> {
    let mut file = M4a::new(alac, &[]);
    file.packets = vec![packet];
    file.durations = vec![frames];
    file.build()
}

fn refused(bytes: &[u8], expected: &str) {
    let error = decode_bytes(bytes).unwrap_err();
    assert!(error.to_string().contains(expected), "{expected}: {error}");
}

#[test]
fn an_m4a_cut_at_any_length_is_refused_and_leaves_nothing() {
    let file = small();
    for to in targets("m4a") {
        for cut in 0..file.len() {
            assert_refused(&convert_bytes(&file[..cut], "m4a", to), "m4a");
        }
        assert!(convert_bytes(&file, "m4a", to).result.is_ok());
    }
}

#[test]
fn an_ffmpeg_file_cut_anywhere_is_refused() {
    let file = std::fs::read(fixture("stereo16")).unwrap();
    for cut in (0..file.len()).step_by(211) {
        assert_refused(
            &convert_bytes(&file[..cut], "m4a", OutputFormat::Wav),
            "m4a",
        );
    }
}

#[test]
fn any_flipped_byte_converts_or_refuses_cleanly() {
    let file = small();
    parallel::for_each(&Vec::from_iter(0..file.len()), |&at| {
        for mask in [0x01, 0x80, 0xFF] {
            let mut damaged = file.clone();
            damaged[at] ^= mask;
            assert_every_route_clean(&damaged, "m4a");
        }
    });
}

#[test]
fn corrupt_compressed_packets_convert_or_refuse_cleanly() {
    let file = std::fs::read(fixture("surround16")).unwrap();
    let mdat = position_of(&file, b"mdat") + 4;
    let mut state = 0x9E37_79B9_u32;
    for at in (mdat..mdat + 20_000.min(file.len() - mdat)).step_by(37) {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mut damaged = file.clone();
        damaged[at] ^= (state >> 24) as u8 | 1;
        assert_converted_or_refused(
            &convert_bytes(&damaged, "m4a", OutputFormat::Wav),
            "m4a",
            OutputFormat::Wav,
        );
    }
}

#[test]
fn random_packets_never_panic() {
    let (alac, _) = stereo(0);
    let mut state = 0x2545_F491_u32;
    for length in 1..400 {
        let packet: Vec<u8> = (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        let _ = decode_bytes(&with_packet(alac, packet, 1024));
    }
}

#[test]
fn element_headers_that_break_the_format_are_refused() {
    let (alac, _) = stereo(0);
    let mut out = BitWriter::default();
    element_header(&mut out, 1, Some(1025), true);
    refused(
        &with_packet(alac, out.finish(), 1024),
        "holds 1025 samples, more than the 1024",
    );

    let mut out = BitWriter::default();
    out.put(1, 3);
    out.put(0, 4);
    out.put(0x800, 12);
    refused(&with_packet(alac, out.finish(), 1024), "reserved bits");

    let mut out = BitWriter::default();
    out.put(1, 3);
    out.put(0, 4);
    out.put(0, 12);
    out.put(0b0110, 4);
    refused(&with_packet(alac, out.finish(), 1024), "impossible amount");

    let mut out = BitWriter::default();
    out.put(2, 3);
    refused(&with_packet(alac, out.finish(), 1024), "element 2");

    let mut out = BitWriter::default();
    out.put(7, 3);
    refused(
        &with_packet(alac, out.finish(), 1024),
        "ends before all its channels",
    );

    let packet = verbatim_packet(
        &Alac {
            frame_length: 1024,
            ..alac
        },
        &frames_of(2, 100, 16, fixture_sample),
    );
    refused(
        &with_packet(alac, packet[..packet.len() / 2].to_vec(), 100),
        "shorter",
    );
}

#[test]
fn elements_with_different_lengths_in_one_packet_are_refused() {
    let alac = Alac {
        rate: 44_100,
        channels: 3,
        depth: 16,
        frame_length: 64,
    };
    let mut out = BitWriter::default();
    element_header(&mut out, 0, Some(4), true);
    (0..2).for_each(|_| out.put(0, 32));
    element_header(&mut out, 1, Some(8), true);
    (0..8).for_each(|_| out.put(0, 32));
    out.put(7, 3);
    refused(
        &with_packet(alac, out.finish(), 4),
        "different sample counts",
    );
}

#[test]
fn sample_tables_that_contradict_the_file_are_refused() {
    let (alac, frames) = stereo(3_000);
    let mut file = M4a::new(alac, &frames);
    file.durations[0] += 1;
    refused(&file.build(), "before the audio its sample table declares");

    let mut file = M4a::new(alac, &frames);
    file.durations.pop();
    refused(
        &file.build(),
        "time-to-sample table and the sample sizes disagree",
    );

    let mut file = M4a::new(alac, &frames);
    file.packets[1] = vec![0; 1024 * 2 * 4 + 2048];
    refused(&file.build(), "larger than its configuration allows");

    let mut bytes = M4a::new(alac, &frames).build();
    let stco = position_of(&bytes, b"stco");
    bytes[stco + 12..stco + 16].copy_from_slice(&u32::MAX.to_be_bytes());
    refused(&bytes, "past the end of the file");

    let mut bytes = M4a::new(alac, &frames).build();
    let stsc = position_of(&bytes, b"stsc");
    bytes[stsc + 12..stsc + 16].copy_from_slice(&2_u32.to_be_bytes());
    refused(&bytes, "out of order");

    let mut bytes = M4a::new(alac, &frames).build();
    let stsz = position_of(&bytes, b"stsz");
    bytes[stsz + 12..stsz + 16].copy_from_slice(&u32::MAX.to_be_bytes());
    refused(&bytes, "more entries than it holds");
}

#[test]
fn boxes_that_lie_about_their_size_are_refused() {
    let mut bytes = small();
    let moov = position_of(&bytes, b"moov");
    bytes[moov - 4..moov].copy_from_slice(&u32::MAX.to_be_bytes());
    refused(&bytes, "more bytes than the file holds");

    let mut bytes = small();
    let trak = position_of(&bytes, b"trak");
    bytes[trak - 4..trak].copy_from_slice(&0x00FF_FFFF_u32.to_be_bytes());
    refused(&bytes, "more bytes than its parent holds");

    refused(&[0, 0, 0, 8, b'f', b'r', b'e', b'e'], "no moov box");
}

#[test]
fn an_oversized_moov_is_refused_before_it_is_read() {
    let mut bytes = boxed(b"ftyp", b"M4A \0\0\0\0");
    bytes.extend((33_u32 << 20).to_be_bytes());
    bytes.extend(b"moov");
    bytes.resize(bytes.len() + (33 << 20) - 8, 0);
    refused(&bytes, "moov box of");
}

fn peak(frames: usize) -> usize {
    let (alac, source) = stereo(frames);
    let file = M4a::new(
        Alac {
            frame_length: 4096,
            ..alac
        },
        &source,
    );
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.m4a", &file.build());
    let output = dir.path().join("out.wav");
    let cancellation = ConversionCancellation::new();
    let request = AudioRequest {
        input: &input,
        output: &output,
        options: &AudioOptions::default(),
        limits: &AudioLimits::default(),
        on_existing: OnExisting::Replace,
        cancellation: &cancellation,
    };
    convert_audio(
        &request,
        &mut open_m4a(&input).unwrap(),
        &mut WavEncoder::default(),
        |_| {},
    )
    .unwrap()
    .peak_memory_bytes
}

#[test]
fn memory_grows_only_by_the_sample_table() {
    let small = peak(20_000);
    let large = peak(160_000);
    let packets = 160_000_usize.div_ceil(4096) - 20_000_usize.div_ceil(4096);
    assert!(large >= small);
    assert!(large - small <= packets * 16, "{small} -> {large}");
}

#[test]
fn cancelling_midway_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.flac");
    let error =
        convert_cancelled_midway(&fixture("stereo16"), &output, OutputFormat::Flac).unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert!(names(dir.path()).is_empty());
}

#[test]
fn declared_limits_apply_to_an_m4a() {
    let (alac, frames) = stereo(3_000);
    let mut file = M4a::new(alac, &frames);
    file.durations[0] = u32::MAX;
    let error = decode_bytes(&file.build()).unwrap_err();
    assert_eq!(refusal(&error), "audio-duration-limit", "{error}");
}

#[test]
fn exactly_the_largest_number_of_top_level_boxes_is_read_and_one_more_is_refused() {
    let mut bytes = small();
    let free = boxed(b"free", &[]);
    for _ in 0..65_536 - 3 {
        bytes.extend(&free);
    }
    assert!(decode_bytes(&bytes).is_ok());
    bytes.extend(&free);
    refused(&bytes, "too many top-level boxes");
}

fn with_moov_children(extra: usize) -> Vec<u8> {
    let (alac, frames) = stereo(40);
    let mut file = M4a::new(
        Alac {
            frame_length: 16,
            ..alac
        },
        &frames,
    );
    file.extra_traks = vec![boxed(b"free", &[]); extra];
    file.build()
}

#[test]
fn exactly_the_largest_number_of_children_in_a_box_is_read_and_one_more_is_refused() {
    assert!(decode_bytes(&with_moov_children(65_536 - 2)).is_ok());
    refused(&with_moov_children(65_536 - 1), "too many children");
}

#[test]
fn one_to_seven_bytes_after_the_last_box_are_a_header_cut_short() {
    for extra in 1..8 {
        let mut bytes = small();
        bytes.extend(vec![0; extra]);
        refused(&bytes, "ends inside a box header");
    }
}

#[test]
fn a_moov_box_with_size_zero_runs_to_the_end_of_the_file() {
    let bytes = small();
    let expected = decode_bytes(&bytes).unwrap();
    let mut zero = bytes.clone();
    let at = position_of(&bytes, b"moov") - 4;
    zero[at..at + 4].copy_from_slice(&0_u32.to_be_bytes());
    assert_eq!(decode_bytes(&zero).unwrap(), expected);
}

#[test]
fn a_first_box_with_a_64_bit_size_reads() {
    let bytes = small();
    let expected = decode_bytes(&bytes).unwrap();
    let mut wide = vec![0, 0, 0, 1];
    wide.extend(b"ftyp");
    wide.extend(28_u64.to_be_bytes());
    wide.extend(b"M4A \0\0\0\0M4A ");
    wide.extend(&bytes[28..]);
    assert_eq!(wide.len(), bytes.len());
    assert_eq!(decode_bytes(&wide).unwrap(), expected);
}

#[test]
fn every_box_size_from_2_to_7_is_impossible() {
    for size in 2..=7_u32 {
        let mut bytes = small();
        bytes[..4].copy_from_slice(&size.to_be_bytes());
        refused(&bytes, "impossible size");
    }
}

#[test]
fn a_last_child_with_size_zero_keeps_its_whole_body() {
    let (alac, frames) = stereo(500);
    let mut file = M4a::new(alac, &frames);
    file.ilst = vec![text_item(b"\xA9nam", "Name")];
    let mut bytes = file.build();
    let at = position_of(&bytes, b"udta") - 4;
    bytes[at..at + 4].copy_from_slice(&0_u32.to_be_bytes());
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "in.m4a", &bytes);
    use iqleb_core::audio::PcmDecoder;
    let decoder = iqleb_core::audio::open_m4a(&path).unwrap();
    assert_eq!(decoder.tags().title.as_deref(), Some("Name"));
}

#[test]
fn a_child_with_a_64_bit_size_keeps_its_body() {
    let (alac, frames) = stereo(500);
    let mut file = M4a::new(alac, &frames);
    file.ilst = vec![text_item(b"\xA9nam", "Name")];
    let bytes = file.build();
    let word = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    let moov = position_of(&bytes, b"moov") - 4;
    let udta = position_of(&bytes, b"udta") - 4;
    let size = word(udta) as usize;
    assert_eq!(udta + size, moov + word(moov) as usize);
    let mut wide = bytes[..udta].to_vec();
    wide.extend([0, 0, 0, 1]);
    wide.extend(b"udta");
    wide.extend((size as u64 + 8).to_be_bytes());
    wide.extend(&bytes[udta + 8..]);
    wide[moov..moov + 4].copy_from_slice(&(word(moov) + 8).to_be_bytes());
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "in.m4a", &wide);
    use iqleb_core::audio::PcmDecoder;
    let decoder = iqleb_core::audio::open_m4a(&path).unwrap();
    assert_eq!(decoder.tags().title.as_deref(), Some("Name"));
}
