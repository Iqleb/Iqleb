use std::path::PathBuf;

use super::matroska_blocks::{laced, maximal_lace_sizes};
use super::nesting::nested_wave;
use super::support::*;
use super::timestamps::fragmented;

fn corpus(target: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus")
        .join(target)
}

fn bmff_seeds() -> Vec<(&'static str, Vec<u8>)> {
    let mut min_offset = Mp4::samples(10, 100);
    min_offset.ctts = Some(vec![(1, i32::MIN), (9, 0)]);
    let mut traf = full(b"tfhd", 0, 0, &1_u32.to_be_bytes());
    traf.extend(full(b"trun", 0, 0, &u32::MAX.to_be_bytes()));
    let mut moof = full(b"mfhd", 0, 0, &1_u32.to_be_bytes());
    moof.extend(bx(b"traf", &traf));
    let mut overlapping = Mp4::samples(1, 2048);
    overlapping.stts = vec![(100, 40)];
    overlapping.sizes = Sizes::Table(vec![2048; 100]);
    overlapping.chunks = Some(vec![Mp4::payload_offset(); 100]);
    let mut deep = Mp4::samples(4, 50);
    deep.entry_extra = nested_wave(40);
    let mut still = Mp4::samples(10, 100);
    still.stts = vec![(10, 0)];
    let mut one_chunk = Mp4::samples(10, 100);
    one_chunk.stsc = vec![(1, u32::MAX, 1)];
    one_chunk.chunks = Some(vec![Mp4::payload_offset()]);
    vec![
        ("hostile_ctts_minimum_offset", min_offset.build()),
        (
            "hostile_trun_count_without_fields",
            fragmented(&[bx(b"moof", &moof)]),
        ),
        ("hostile_overlapping_samples", overlapping.build()),
        (
            "hostile_fragments_backwards",
            fragmented(&[
                fragment(1, 1000, &[(40, 30), (40, 30)], true),
                fragment(1, 0, &[(40, 30), (40, 30)], true),
            ]),
        ),
        (
            "hostile_fragment_time_maximum",
            fragmented(&[fragment(1, u64::MAX, &[(u32::MAX, 30), (40, 30)], true)]),
        ),
        ("hostile_nested_wave_boxes", deep.build()),
        ("hostile_zero_duration_samples", still.build()),
        ("hostile_one_chunk_of_every_sample", one_chunk.build()),
    ]
}

fn mkv_seeds() -> Vec<(&'static str, Vec<u8>)> {
    let mut stripped = Mkv::new();
    stripped.track_extra = strip_encoding(&vec![0xAB; 64 << 10]);
    let mut payload = vec![255_u8];
    payload.extend([0; 255]);
    stripped.clusters = vec![cluster(0, &[simple_block(1, 0, 0x82, &payload)])];
    let mut late = Mkv::new();
    late.clusters = vec![cluster(u64::MAX, &frames(3, 10))];
    let mut backwards = Mkv::new();
    backwards.clusters = vec![
        cluster(5000, &frames(3, 10)),
        cluster(0, &frames(3, 10)),
        cluster(2500, &frames(3, 10)),
    ];
    let mut huge_segment = Mkv::with_blocks(&frames(4, 50));
    huge_segment.segment_size = Some(1 << 50);
    let mut many_tracks = Mkv::with_blocks(&frames(4, 50));
    many_tracks.tracks = 300;
    let mut atoms = Vec::new();
    for i in 0..300_u64 {
        let mut atom = el_uint(0x73C4, i + 1);
        atom.extend(el_uint(0x91, i * 1_000_000));
        atoms.extend(el(0xB6, &atom));
    }
    let mut chapters = Mkv::with_blocks(&frames(4, 50));
    chapters.header_extra = el(0x1043_A770, &el(0x45B9, &atoms));
    vec![
        (
            "hostile_ebml_lace_maximal_sizes",
            Mkv::with_blocks(&[laced(3, 256, &maximal_lace_sizes())]).build(),
        ),
        (
            "hostile_xiph_lace_of_empty_frames",
            Mkv::with_blocks(&[laced(1, 256, &[0; 255])]).build(),
        ),
        ("hostile_stripped_prefix_across_a_lace", stripped.build()),
        ("hostile_cluster_time_maximum", late.build()),
        ("hostile_clusters_backwards", backwards.build()),
        ("hostile_segment_larger_than_the_file", huge_segment.build()),
        ("hostile_many_tracks", many_tracks.build()),
        ("hostile_many_chapters", chapters.build()),
    ]
}

fn patched(name: &str, kind: &[u8; 4], offset: usize, value: &[u8]) -> Vec<u8> {
    let mut bytes = std::fs::read(fixture(name)).unwrap();
    let at = bytes.windows(4).position(|w| w == kind).unwrap() + offset;
    bytes[at..at + value.len()].copy_from_slice(value);
    bytes
}

fn brand_seeds() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "hostile_3gp_sample_count_maximum",
            patched("phone-h263-amr.3gp", b"stsz", 8, &u32::MAX.to_be_bytes()),
        ),
        (
            "hostile_3g2_channel_count_maximum",
            patched("phone-mpeg4-aac.3g2", b"mp4a", 20, &u16::MAX.to_be_bytes()),
        ),
        (
            "hostile_m4v_chunk_count_maximum",
            patched("itunes-h264-aac.m4v", b"stco", 8, &u32::MAX.to_be_bytes()),
        ),
    ]
}

fn ts_seeds() -> Vec<(&'static str, Vec<u8>)> {
    let mut adaptation_only = Vec::new();
    for _ in 0..64 {
        adaptation_only.extend([0x47, 0x40, 0x00, 0x30, 0xFF]);
        adaptation_only.resize(adaptation_only.len() + 183, 0xAA);
    }
    vec![
        ("hostile_all_sync_bytes", vec![0x47; 188 * 64]),
        (
            "hostile_adaptation_field_fills_every_packet",
            adaptation_only,
        ),
    ]
}

fn ps_seeds() -> Vec<(&'static str, Vec<u8>)> {
    let pack = [
        0x00, 0x00, 0x01, 0xBA, 0x44, 0x00, 0x04, 0x00, 0x04, 0x01, 0x01, 0x89, 0xC3, 0xFF,
    ];
    let mut lying_length = pack.to_vec();
    lying_length.extend([0x00, 0x00, 0x01, 0xE0, 0xFF, 0xFF]);
    lying_length.resize(lying_length.len() + 100, 0x55);
    let mut empty_packets = pack.to_vec();
    for _ in 0..200 {
        empty_packets.extend([0x00, 0x00, 0x01, 0xC0, 0x00, 0x00]);
    }
    vec![
        ("hostile_pes_length_larger_than_the_file", lying_length),
        ("hostile_pes_packets_of_no_length", empty_packets),
    ]
}

fn pinned() -> Vec<(&'static str, &'static str, Vec<u8>)> {
    [
        ("bmff_remux", bmff_seeds()),
        ("bmff_remux", brand_seeds()),
        ("ts_remux", ts_seeds()),
        ("ps_remux", ps_seeds()),
        ("matroska_remux", mkv_seeds()),
    ]
    .into_iter()
    .flat_map(|(target, seeds)| {
        seeds
            .into_iter()
            .map(move |(name, bytes)| (target, name, bytes))
    })
    .collect()
}

#[test]
fn the_committed_hostile_seeds_are_what_the_builders_make() {
    for (target, name, bytes) in pinned() {
        let path = corpus(target).join(name);
        let committed = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(committed == bytes, "{} is out of date", path.display());
    }
}

#[test]
#[ignore = "development only: rewrites the committed hostile fuzz seeds"]
fn rewrite_the_committed_hostile_seeds() {
    for (target, name, bytes) in pinned() {
        std::fs::write(corpus(target).join(name), bytes).unwrap();
    }
}
