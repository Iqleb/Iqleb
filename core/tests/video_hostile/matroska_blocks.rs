use iqleb_core::video::Container;

use super::support::*;

pub fn laced(kind: u8, count: usize, body: &[u8]) -> Vec<u8> {
    let mut payload = vec![(count - 1) as u8];
    payload.extend(body);
    simple_block(1, 0, 0x80 | (kind << 1), &payload)
}

pub fn maximal_lace_sizes() -> Vec<u8> {
    [0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF].repeat(255)
}

fn convert_blocks(blocks: &[Vec<u8>]) -> Outcome {
    convert_bytes(&Mkv::with_blocks(blocks).build(), "mkv", Container::Mp4)
}

#[test]
fn a_xiph_lace_of_256_empty_frames_converts() {
    let outcome = convert_blocks(&[laced(1, 256, &[0; 255])]);
    assert_eq!(outcome.result.unwrap().packets_copied, 256);
}

#[test]
fn laces_that_lie_about_their_sizes_are_refused() {
    let cases: [(&str, Vec<u8>); 5] = [
        (
            "xiph sizes past the block",
            laced(1, 4, &[255, 255, 255, 255, 255, 255, 1, 2]),
        ),
        ("xiph sizes cut short", laced(1, 4, &[10])),
        (
            "fixed lace that does not divide",
            laced(2, 4, &[1, 2, 3, 4, 5]),
        ),
        ("ebml lace negative size", laced(3, 3, &[0x82, 0xC0, 1, 2])),
        ("lace count without sizes", laced(3, 200, &[])),
    ];
    for (what, block) in cases {
        let outcome = convert_blocks(&[block]);
        assert_clean_outcome(&outcome, what);
    }
}

#[test]
fn ebml_lace_sizes_at_the_extremes_never_overflow() {
    let outcome = convert_blocks(&[laced(3, 256, &maximal_lace_sizes())]);
    assert_clean_outcome(&outcome, "255 maximal ebml lace sizes");
    let mut sizes = vec![0x81];
    for _ in 0..254 {
        sizes.extend([0x01, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    }
    let outcome = convert_blocks(&[laced(3, 256, &sizes)]);
    assert_clean_outcome(&outcome, "255 large positive deltas");
}

#[test]
fn a_block_for_an_unknown_track_is_skipped_and_one_without_a_header_is_refused() {
    let skipped = simple_block(9, 0, 0x80, &[1, 2, 3]);
    let outcome = convert_blocks(&[skipped, frames(1, 10).remove(0)]);
    assert_eq!(outcome.result.unwrap().packets_copied, 1);
    let outcome = convert_blocks(&[el(0xA3, &[0x81])]);
    assert_clean_outcome(&outcome, "block cut after the track number");
    let outcome = convert_blocks(&[el(0xA3, &[])]);
    assert_clean_outcome(&outcome, "empty block");
}

#[test]
fn a_file_of_only_empty_clusters_is_refused_as_empty() {
    let mut mkv = Mkv::new();
    mkv.clusters = vec![cluster(0, &[]), cluster(40, &[])];
    let outcome = convert_bytes(&mkv.build(), "mkv", Container::Mp4);
    assert_refused_with(&outcome, "empty-input", "clusters without blocks");
}

#[test]
fn a_block_group_without_a_block_and_a_block_with_two_durations_are_clean() {
    let group = el(0xA0, &el_uint(0x9B, 40));
    let outcome = convert_blocks(&[group, frames(2, 10).remove(0)]);
    assert_clean_outcome(&outcome, "block group without a block");
    let mut inner = el(0xA1, &[0x81, 0x00, 0x00, 0x00, 1, 2, 3]);
    inner.extend(el_uint(0x9B, 40));
    inner.extend(el_uint(0x9B, 80));
    inner.extend(el_uint(0xFB, 0));
    let outcome = convert_blocks(&[el(0xA0, &inner)]);
    assert_clean_outcome(&outcome, "block group with two durations");
}

#[test]
fn a_cluster_without_a_timestamp_or_with_a_huge_one_is_clean() {
    let no_time = el(0x1F43_B675, &frames(2, 10).concat());
    let mut mkv = Mkv::new();
    mkv.clusters = vec![no_time];
    assert_clean_outcome(
        &convert_bytes(&mkv.build(), "mkv", Container::Mp4),
        "cluster without a timestamp",
    );
    for time in [u64::MAX, i64::MAX as u64, 1 << 62] {
        let mut mkv = Mkv::new();
        mkv.clusters = vec![cluster(time, &frames(3, 10))];
        for target in [Container::Mp4, Container::Mkv] {
            assert_clean_outcome(
                &convert_bytes(&mkv.build(), "mkv", target),
                &format!("cluster time {time}"),
            );
        }
    }
}

#[test]
fn thousands_of_tracks_convert_or_are_refused_cleanly() {
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.tracks = 4000;
    let bytes = mkv.build();
    for target in [Container::Mp4, Container::Mkv] {
        assert_clean_outcome(&convert_bytes(&bytes, "mkv", target), "4000 tracks");
    }
}

#[test]
fn thousands_of_chapters_convert_or_are_refused_cleanly() {
    let mut atoms = Vec::new();
    for i in 0..5000_u64 {
        let mut atom = el_uint(0x73C4, i + 1);
        atom.extend(el_uint(0x91, i * 1_000_000));
        let mut display = el(0x85, format!("chapter {i}").as_bytes());
        display.extend(el(0x437C, b"eng"));
        atom.extend(el(0x80, &display));
        atoms.extend(el(0xB6, &atom));
    }
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.header_extra = el(0x1043_A770, &el(0x45B9, &atoms));
    let bytes = mkv.build();
    for target in [Container::Mp4, Container::Mkv] {
        let outcome = convert_bytes(&bytes, "mkv", target);
        assert_clean_outcome(&outcome, "5000 chapters");
    }
}
