use iqleb_core::video::Container;

use super::support::*;

fn at(times: &[i16]) -> Vec<Vec<u8>> {
    times
        .iter()
        .enumerate()
        .map(|(i, time)| simple_block(1, *time, 0x80, &[i as u8; 20]))
        .collect()
}

fn assert_output_reads_back(outcome: &Outcome, what: &str) {
    if let Ok(report) = &outcome.result {
        let (_, packets) = read_all(&outcome.output, &Default::default())
            .unwrap_or_else(|e| panic!("{what}: the output does not read back: {e}"));
        assert_eq!(packets.len() as u64, report.packets_copied, "{what}");
    }
}

#[test]
fn matroska_blocks_whose_times_run_backwards_convert_or_are_refused_cleanly() {
    let orders: [&[i16]; 5] = [
        &[0, 400, 200, 120, 80, 40],
        &[0, 0, 0, 0, 0, 0],
        &[i16::MAX, 0, i16::MIN, 0, i16::MAX, i16::MIN],
        &[-5, -4, -3, -2],
        &[100, 90, 80, 70, 60],
    ];
    for order in orders {
        for target in [Container::Mp4, Container::Mkv, Container::WebM] {
            let outcome = convert_bytes(&Mkv::with_blocks(&at(order)).build(), "mkv", target);
            let what = format!("{order:?} into {target:?}");
            assert_clean_outcome(&outcome, &what);
            assert_output_reads_back(&outcome, &what);
        }
    }
}

#[test]
fn clusters_that_go_back_in_time_convert_or_are_refused_cleanly() {
    let mut mkv = Mkv::new();
    mkv.clusters = vec![
        cluster(5000, &frames(3, 10)),
        cluster(0, &frames(3, 10)),
        cluster(2500, &frames(3, 10)),
    ];
    for target in [Container::Mp4, Container::Mkv] {
        let outcome = convert_bytes(&mkv.build(), "mkv", target);
        assert_clean_outcome(&outcome, "clusters out of order");
        assert_output_reads_back(&outcome, "clusters out of order");
    }
}

pub fn fragmented(fragments: &[Vec<u8>]) -> Vec<u8> {
    let mut mp4 = Mp4::samples(0, 0);
    mp4.sizes = Sizes::Table(Vec::new());
    mp4.stts = Vec::new();
    mp4.chunks = Some(Vec::new());
    mp4.extra_top = fragments.concat();
    mp4.build()
}

#[test]
fn fragments_in_order_convert() {
    let file = fragmented(&[
        fragment(1, 0, &[(40, 30), (40, 30)], true),
        fragment(1, 80, &[(40, 30), (40, 30)], true),
    ]);
    let outcome = convert_bytes(&file, "mp4", Container::Mkv);
    assert_eq!(outcome.result.unwrap().packets_copied, 4);
}

#[test]
fn fragments_whose_decode_times_go_backwards_are_refused() {
    let file = fragmented(&[
        fragment(1, 1000, &[(40, 30), (40, 30)], true),
        fragment(1, 0, &[(40, 30), (40, 30)], true),
    ]);
    let outcome = convert_bytes(&file, "mp4", Container::Mkv);
    assert_refused_with(
        &outcome,
        "video-timestamps",
        "second fragment before the first",
    );
}

#[test]
fn fragment_times_at_the_extremes_convert_or_are_refused_cleanly() {
    for time in [u64::MAX, i64::MAX as u64, 1 << 62, u64::from(u32::MAX)] {
        let file = fragmented(&[
            fragment(1, time, &[(u32::MAX, 30), (u32::MAX, 30)], true),
            fragment(1, time, &[(40, 30)], true),
        ]);
        for target in [Container::Mp4, Container::Mkv] {
            let outcome = convert_bytes(&file, "mp4", target);
            assert_clean_outcome(&outcome, &format!("tfdt {time}"));
        }
    }
}

#[test]
fn a_fragment_for_a_track_the_movie_never_declared_is_skipped() {
    let file = fragmented(&[
        fragment(7, 0, &[(40, 30)], true),
        fragment(1, 0, &[(40, 30)], true),
    ]);
    let outcome = convert_bytes(&file, "mp4", Container::Mkv);
    assert_eq!(outcome.result.unwrap().packets_copied, 1);
}

#[test]
fn a_fragment_run_pointing_outside_the_file_is_refused() {
    let mut file = fragmented(&[fragment(1, 0, &[(40, 30)], true)]);
    let at = file.windows(4).position(|w| w == b"trun").unwrap() + 4 + 4 + 4;
    file[at..at + 4].copy_from_slice(&i32::MAX.to_be_bytes());
    let outcome = convert_bytes(&file, "mp4", Container::Mkv);
    assert_clean_outcome(&outcome, "data offset i32::MAX");
    file[at..at + 4].copy_from_slice(&i32::MIN.to_be_bytes());
    let outcome = convert_bytes(&file, "mp4", Container::Mkv);
    assert_clean_outcome(&outcome, "data offset i32::MIN");
}

#[test]
fn a_file_with_one_packet_at_time_zero_and_no_duration_converts() {
    let mut mp4 = Mp4::samples(1, 50);
    mp4.stts = vec![(1, 0)];
    let outcome = convert_bytes(&mp4.build(), "mp4", Container::Mkv);
    assert_eq!(outcome.result.unwrap().presented_micros, 0);
}

#[test]
fn a_fragment_header_that_lies_about_its_size_is_refused_not_dropped() {
    let good = fragmented(&[
        fragment(1, 0, &[(40, 30), (40, 30)], true),
        fragment(1, 80, &[(40, 30), (40, 30)], true),
    ]);
    let second = good.windows(4).rposition(|w| w == b"moof").unwrap() - 4;
    for size in [8_u32, u32::MAX, 0x7FFF_FFFF] {
        let mut file = good.clone();
        file[second..second + 4].copy_from_slice(&size.to_be_bytes());
        let outcome = convert_bytes(&file, "mp4", Container::Mkv);
        assert_refused_with(&outcome, "read-failed", &format!("moof size {size}"));
    }
    let mut file = good.clone();
    let traf = file.windows(4).rposition(|w| w == b"traf").unwrap() - 4;
    file[traf..traf + 4].copy_from_slice(&8_u32.to_be_bytes());
    let outcome = convert_bytes(&file, "mp4", Container::Mkv);
    assert_refused_with(&outcome, "read-failed", "traf of size 8");
}
