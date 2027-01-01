use iqleb_core::video::Container;

use super::support::*;

const VP9_TARGETS: [Container; 3] = [Container::Mp4, Container::Mkv, Container::WebM];

fn all_targets(bytes: &[u8], what: &str) {
    for target in VP9_TARGETS {
        assert_clean_outcome(&convert_bytes(bytes, "mp4", target), what);
    }
}

#[test]
fn the_builder_makes_a_file_every_target_accepts() {
    let file = Mp4::samples(60, 100).build();
    for target in VP9_TARGETS {
        let outcome = convert_bytes(&file, "mp4", target);
        assert_eq!(outcome.result.unwrap().packets_copied, 60, "{target:?}");
    }
}

#[test]
fn a_table_that_declares_more_samples_than_it_holds_is_refused() {
    let mut mp4 = Mp4::samples(10, 100);
    mp4.sizes = Sizes::Constant {
        size: 100,
        count: 4000,
    };
    mp4.stts = vec![(4000, 40)];
    let outcome = convert_bytes(&mp4.build(), "mp4", Container::Mkv);
    assert_refused_with(
        &outcome,
        "read-failed",
        "constant size over a short chunk table",
    );
}

#[test]
fn a_sample_beyond_the_end_of_the_file_is_refused() {
    let mut mp4 = Mp4::samples(10, 100);
    mp4.sizes = Sizes::Table(vec![u32::MAX; 10]);
    all_targets(&mp4.build(), "sample size u32::MAX");
    let mut mp4 = Mp4::samples(10, 100);
    mp4.chunks = Some(vec![u32::MAX; 10]);
    all_targets(&mp4.build(), "chunk offset u32::MAX");
}

#[test]
fn a_chunk_table_that_runs_out_before_the_samples_is_refused() {
    let mut mp4 = Mp4::samples(10, 100);
    mp4.chunks = Some(vec![Mp4::payload_offset(); 3]);
    mp4.stsc = vec![(1, 1, 1)];
    let outcome = convert_bytes(&mp4.build(), "mp4", Container::Mkv);
    assert_refused_with(&outcome, "read-failed", "three chunks for ten samples");
}

#[test]
fn run_tables_that_contradict_each_other_never_panic() {
    type Edit = Box<dyn Fn(&mut Mp4)>;
    let cases: [(&str, Edit); 8] = [
        (
            "stsc starts at chunk 0",
            Box::new(|m| m.stsc = vec![(0, 1, 1)]),
        ),
        (
            "stsc runs descend",
            Box::new(|m| m.stsc = vec![(5, 1, 1), (1, 3, 1)]),
        ),
        (
            "stsc takes no samples",
            Box::new(|m| m.stsc = vec![(1, 0, 1)]),
        ),
        (
            "stsc takes u32::MAX per chunk",
            Box::new(|m| m.stsc = vec![(1, u32::MAX, 1)]),
        ),
        ("stts empty", Box::new(|m| m.stts = Vec::new())),
        (
            "stts longer than the samples",
            Box::new(|m| m.stts = vec![(u32::MAX, 40)]),
        ),
        (
            "stts durations of u32::MAX",
            Box::new(|m| m.stts = vec![(10, u32::MAX)]),
        ),
        (
            "ctts longer than the samples",
            Box::new(|m| m.ctts = Some(vec![(u32::MAX, 80)])),
        ),
    ];
    for (what, edit) in cases {
        let mut mp4 = Mp4::samples(10, 100);
        edit(&mut mp4);
        all_targets(&mp4.build(), what);
    }
}

#[test]
fn composition_offsets_at_the_extremes_never_panic() {
    for offsets in [
        vec![(1, i32::MIN), (1, 0), (8, 0)],
        vec![(1, i32::MIN), (9, i32::MAX)],
        vec![(10, i32::MIN)],
        vec![(10, i32::MAX)],
    ] {
        let mut mp4 = Mp4::samples(10, 100);
        mp4.ctts = Some(offsets.clone());
        all_targets(&mp4.build(), &format!("{offsets:?}"));
    }
}

#[test]
fn timescales_at_the_extremes_never_panic() {
    for timescale in [0, 1, 3, 90_000, u32::MAX] {
        let mut mp4 = Mp4::samples(10, 100);
        mp4.timescale = timescale;
        all_targets(&mp4.build(), &format!("timescale {timescale}"));
    }
}

#[test]
fn edit_lists_at_the_extremes_never_panic() {
    for (duration, time) in [
        (u32::MAX, i32::MIN),
        (u32::MAX, i32::MAX),
        (0, -1),
        (0, 0),
        (1, -1),
    ] {
        let mut body = 1_u32.to_be_bytes().to_vec();
        body.extend(duration.to_be_bytes());
        body.extend(time.to_be_bytes());
        body.extend(0x0001_0000_u32.to_be_bytes());
        let mut mp4 = Mp4::samples(10, 100);
        mp4.edit_list = Some(full(b"elst", 0, 0, &body));
        all_targets(&mp4.build(), &format!("elst {duration} {time}"));
    }
    let mut body = 1_u32.to_be_bytes().to_vec();
    body.extend(u64::MAX.to_be_bytes());
    body.extend(i64::MIN.to_be_bytes());
    body.extend(0x0001_0000_u32.to_be_bytes());
    let mut mp4 = Mp4::samples(10, 100);
    mp4.edit_list = Some(full(b"elst", 1, 0, &body));
    all_targets(&mp4.build(), "elst version 1 at the extremes");
}

#[test]
fn zero_duration_samples_convert_or_are_refused_cleanly() {
    let mut mp4 = Mp4::samples(10, 100);
    mp4.stts = vec![(10, 0)];
    all_targets(&mp4.build(), "every delta zero");
}

#[test]
fn zero_byte_samples_convert_or_are_refused_cleanly() {
    let mut mp4 = Mp4::samples(10, 0);
    mp4.chunks = Some(vec![Mp4::payload_offset(); 10]);
    all_targets(&mp4.build(), "ten empty samples");
}

fn other_configuration() -> Vec<u8> {
    bx(b"vpcC", &[1, 0, 0, 0, 30, 0, 0, 0])
}

#[test]
fn a_track_that_uses_a_second_sample_description_is_refused() {
    let mut mp4 = Mp4::samples(10, 100);
    mp4.second_entry_extra = Some(other_configuration());
    mp4.stsc = vec![(1, 1, 1), (6, 1, 2)];
    for target in VP9_TARGETS {
        let outcome = convert_bytes(&mp4.build(), "mp4", target);
        let error = outcome.result.as_ref().unwrap_err().to_string();
        assert!(error.contains("several sample descriptions"), "{error}");
        assert_eq!(outcome.left().len(), 1);
    }
}

#[test]
fn a_second_sample_description_that_changes_nothing_still_converts() {
    let mut unused = Mp4::samples(10, 100);
    unused.second_entry_extra = Some(other_configuration());
    let mut same = Mp4::samples(10, 100);
    same.second_entry_extra = Some(bx(b"free", &[1]));
    same.stsc = vec![(1, 1, 1), (6, 1, 2)];
    for mp4 in [unused, same] {
        let outcome = convert_bytes(&mp4.build(), "mp4", Container::Mkv);
        assert_eq!(outcome.result.unwrap().packets_copied, 10);
    }
}

#[test]
fn a_fragment_that_uses_a_second_sample_description_is_refused() {
    for (description, converts) in [(Some(1), true), (Some(2), false)] {
        let mut mp4 = Mp4::samples(0, 0);
        mp4.second_entry_extra = Some(other_configuration());
        mp4.sizes = Sizes::Table(Vec::new());
        mp4.stts = Vec::new();
        mp4.chunks = Some(Vec::new());
        mp4.extra_top = fragment_with_description(1, 0, &[(40, 30)], true, description);
        let outcome = convert_bytes(&mp4.build(), "mp4", Container::Mkv);
        assert_eq!(outcome.result.is_ok(), converts, "{description:?}");
        assert_eq!(outcome.left().len(), 1 + usize::from(converts));
    }
}
