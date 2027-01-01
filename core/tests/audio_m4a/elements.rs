use super::support::*;

fn config(channels: u8, depth: u8, frame_length: u32) -> Alac {
    Alac {
        rate: 44_100,
        channels,
        depth,
        frame_length,
    }
}

fn file(alac: Alac, packet: Vec<u8>, frames: u32) -> Vec<u8> {
    let mut file = M4a::new(alac, &[]);
    file.packets = vec![packet];
    file.durations = vec![frames];
    file.build()
}

fn fill(out: &mut BitWriter) {
    out.put(6, 3);
    out.put(0, 4);
}

fn compressed(out: &mut BitWriter, tag: u32, partial: Option<usize>, order: &[i16]) {
    element_header(out, tag, partial, false);
    out.put(0, 16);
    let streams = if tag == 1 { 2 } else { 1 };
    for _ in 0..streams {
        out.put(9, 8);
        out.put(4 << 5 | order.len() as u64, 8);
        for coef in order {
            out.put(u64::from(*coef as u16), 16);
        }
    }
}

fn escaped(out: &mut BitWriter, coded: u32, width: u32) {
    out.put(0x1FF, 9);
    out.put(u64::from(coded), width);
}

fn exact_packet() -> Vec<u8> {
    let mut out = BitWriter::default();
    (0..3).for_each(|_| fill(&mut out));
    element_header(&mut out, 0, None, true);
    out.put(0x8_0001, 20);
    out.finish()
}

#[test]
fn a_packet_that_ends_exactly_after_its_last_channel_decodes() {
    assert_eq!(exact_packet().len(), 8);
    let decoded = decode_bytes(&file(config(1, 20, 1), exact_packet(), 1)).unwrap();
    assert_eq!(decoded, pcm_bytes(&[vec![-0x7_FFFF]], 20));
}

#[test]
fn a_packet_that_ends_exactly_before_a_channel_is_refused_by_name() {
    let error = decode_bytes(&file(config(2, 20, 1), exact_packet(), 1)).unwrap_err();
    assert!(
        error.to_string().contains("ends before all its channels"),
        "{error}"
    );
}

#[test]
fn data_and_fill_elements_are_skipped_with_their_extended_counts() {
    let frames = frames_of(2, 4, 16, fixture_sample);
    let mut out = BitWriter::default();
    fill(&mut out);
    out.put(4, 3);
    out.put(0, 4);
    out.put(1, 1);
    out.put(255, 8);
    out.put(2, 8);
    out.put(0, 1);
    (0..257).for_each(|_| out.put(0xA5, 8));
    out.put(6, 3);
    out.put(15, 4);
    out.put(3, 8);
    (0..17).for_each(|_| out.put(0x5A, 8));
    element_header(&mut out, 1, None, true);
    for frame in &frames {
        out.put(u64::from(frame[0] as u16), 16);
        out.put(u64::from(frame[1] as u16), 16);
    }
    out.put(7, 3);
    let decoded = decode_bytes(&file(config(2, 16, 4), out.finish(), 4)).unwrap();
    assert_eq!(decoded, pcm_bytes(&frames, 16));
}

#[test]
fn a_partial_packet_may_hold_exactly_the_configured_length() {
    let alac = config(2, 16, 64);
    let frames = frames_of(2, 64, 16, fixture_sample);
    let mut out = BitWriter::default();
    element_header(&mut out, 1, Some(64), true);
    for frame in &frames {
        out.put(u64::from(frame[0] as u16), 16);
        out.put(u64::from(frame[1] as u16), 16);
    }
    out.put(7, 3);
    assert_eq!(
        decode_bytes(&file(alac, out.finish(), 64)).unwrap(),
        pcm_bytes(&frames, 16)
    );
}

#[test]
fn an_uncompressed_mono_element_with_a_shift_reads_the_narrower_width() {
    let mut out = BitWriter::default();
    out.put(0, 3);
    out.put(0, 4);
    out.put(0, 12);
    out.put(0b0011, 4);
    out.put(0xFFFE, 16);
    out.put(0x0003, 16);
    out.put(7, 3);
    let decoded = decode_bytes(&file(config(1, 24, 2), out.finish(), 2)).unwrap();
    assert_eq!(decoded, pcm_bytes(&[vec![-2], vec![3]], 24));
}

#[test]
fn compressed_32_bit_mono_reads_full_width_escapes() {
    let mut out = BitWriter::default();
    compressed(&mut out, 0, Some(3), &[]);
    for coded in [0x2_0000, 0x2_0001, 0xFFFF_FFFE] {
        escaped(&mut out, coded, 32);
    }
    out.put(7, 3);
    let decoded = decode_bytes(&file(config(1, 32, 4), out.finish(), 3)).unwrap();
    assert_eq!(
        decoded,
        pcm_bytes(&[vec![0x1_0000], vec![-0x1_0001], vec![0x7FFF_FFFF]], 32)
    );
}

#[test]
fn a_compressed_32_bit_pair_without_a_shift_is_refused() {
    let mut out = BitWriter::default();
    compressed(&mut out, 1, Some(1), &[]);
    let error = decode_bytes(&file(config(2, 32, 4), out.finish(), 1)).unwrap_err();
    assert!(
        error.to_string().contains("impossible sample width"),
        "{error}"
    );
}

#[test]
fn a_predictor_longer_than_the_packet_only_warms_up() {
    let mut out = BitWriter::default();
    compressed(&mut out, 0, Some(2), &[1, 2, 3, 4]);
    escaped(&mut out, 2_000, 16);
    escaped(&mut out, 3_000, 16);
    out.put(7, 3);
    let decoded = decode_bytes(&file(config(1, 16, 8), out.finish(), 2)).unwrap();
    assert_eq!(decoded, pcm_bytes(&[vec![1_000], vec![2_500]], 16));
}

#[test]
fn the_largest_packet_length_and_rice_limit_are_accepted() {
    let frames = frames_of(2, 300, 16, fixture_sample);
    let mut alac = config(2, 16, 1 << 16);
    let mut file = M4a::new(alac, &frames);
    assert_eq!(decode_bytes(&file.build()).unwrap(), pcm_bytes(&frames, 16));
    alac.frame_length = 512;
    let mut cookie = alac.cookie();
    cookie[8] = 31;
    file = M4a::new(alac, &frames);
    file.entry = audio_entry(b"alac", &alac, 0, &full(b"alac", 0, &cookie));
    assert_eq!(decode_bytes(&file.build()).unwrap(), pcm_bytes(&frames, 16));
}
