use super::support::*;

fn mono(depth: u8, frame_length: u32) -> Alac {
    Alac {
        rate: 44_100,
        channels: 1,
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

fn header(out: &mut BitWriter, order: usize) {
    element_header(out, 0, None, false);
    out.put(0, 16);
    out.put(9, 8);
    out.put(4 << 5 | order as u64, 8);
    for _ in 0..order {
        out.put(1, 16);
    }
}

fn escaped(out: &mut BitWriter, coded: u32) {
    out.put(0x1FF, 9);
    out.put(u64::from(coded), 16);
}

#[test]
fn a_first_order_packet_longer_than_its_span_adds_each_residual_to_the_previous_sample() {
    let mut out = BitWriter::default();
    header(&mut out, 31);
    for _ in 0..40 {
        escaped(&mut out, 4);
    }
    out.put(7, 3);
    let decoded = decode_bytes(&file(mono(16, 40), out.finish(), 40)).unwrap();
    let expected: Vec<Vec<i32>> = (1..=40).map(|value| vec![value * 2]).collect();
    assert_eq!(decoded, pcm_bytes(&expected, 16));
}

#[test]
fn a_last_residual_cut_short_is_refused_as_ending_inside_its_residuals() {
    let mut out = BitWriter::default();
    header(&mut out, 0);
    for _ in 0..3 {
        escaped(&mut out, 4);
    }
    out.put(0x1FF, 9);
    let error = decode_bytes(&file(mono(16, 4), out.finish(), 4)).unwrap_err();
    assert!(
        error.to_string().contains("ends inside its residuals"),
        "{error}"
    );
}
