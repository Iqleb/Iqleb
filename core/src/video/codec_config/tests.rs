use super::AlacTiming;

fn config(frame_length: u32, sample_rate: u32) -> Vec<u8> {
    let mut out = frame_length.to_be_bytes().to_vec();
    out.extend_from_slice(&[0; 16]);
    out.extend_from_slice(&sample_rate.to_be_bytes());
    out
}

fn packet(element: u64, samples: Option<u32>) -> Vec<u8> {
    let bits = (element << 61)
        | (u64::from(samples.is_some()) << 44)
        | (u64::from(samples.unwrap_or(0)) << 9);
    bits.to_be_bytes().to_vec()
}

#[test]
fn a_whole_alac_packet_holds_the_configured_samples() {
    let timing = AlacTiming::new(&config(4096, 48_000)).unwrap();
    assert_eq!(timing.packet_samples(&packet(1, None)), 4096);
}

#[test]
fn a_short_alac_packet_states_its_samples() {
    let timing = AlacTiming::new(&config(4096, 48_000)).unwrap();
    for element in [0, 1, 3] {
        assert_eq!(timing.packet_samples(&packet(element, Some(2944))), 2944);
    }
}

#[test]
fn an_alac_packet_never_counts_more_than_the_configuration_allows() {
    let timing = AlacTiming::new(&config(4096, 48_000)).unwrap();
    assert_eq!(timing.packet_samples(&packet(1, Some(u32::MAX))), 4096);
}

#[test]
fn an_alac_packet_that_starts_with_another_element_or_ends_early_counts_as_whole() {
    let timing = AlacTiming::new(&config(4096, 48_000)).unwrap();
    assert_eq!(timing.packet_samples(&packet(4, Some(7))), 4096);
    assert_eq!(timing.packet_samples(&packet(1, Some(7))[..4]), 4096);
    assert_eq!(timing.packet_samples(&[]), 4096);
}

#[test]
fn an_alac_configuration_without_a_length_or_a_rate_gives_no_timing() {
    assert!(AlacTiming::new(&config(0, 48_000)).is_none());
    assert!(AlacTiming::new(&config(4096, 0)).is_none());
    let whole = config(4096, 48_000);
    assert!(AlacTiming::new(&whole[..23]).is_none());
    assert!(AlacTiming::new(&[whole, vec![0]].concat()).is_none());
}
