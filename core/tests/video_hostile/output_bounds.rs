use iqleb_core::video::Container;

use super::support::*;

fn overlapping(count: usize, size: usize) -> Mp4 {
    let mut mp4 = Mp4::samples(1, size);
    mp4.stts = vec![(count as u32, 40)];
    mp4.sizes = Sizes::Table(vec![size as u32; count]);
    mp4.chunks = Some(vec![Mp4::payload_offset(); count]);
    mp4
}

#[test]
fn a_file_whose_planned_output_is_over_the_limit_is_refused_before_anything_is_written() {
    let outcome = convert_with(
        &Mp4::samples(60, 100).build(),
        "mp4",
        Container::Mkv,
        &limited(|l| l.max_output_bytes = 1),
    );
    assert_refused_with(&outcome, "video-output-limit", "limit of one byte");
}

#[test]
fn samples_that_all_point_at_the_same_bytes_cannot_write_more_than_the_output_limit() {
    let bytes = overlapping(100, 256 << 10).build();
    for target in [Container::Mkv, Container::Mp4] {
        let outcome = convert_with(
            &bytes,
            "mp4",
            target,
            &limited(|l| l.max_output_bytes = 4 << 20),
        );
        assert_refused_with(&outcome, "video-output-limit", &format!("{target:?}"));
        assert!(!outcome.output.exists());
    }
}

#[test]
fn packet_bytes_equal_to_the_output_limit_convert_and_one_byte_less_is_refused() {
    let size = 64 << 10;
    let count = 40;
    let bytes = overlapping(count, size).build();
    let total = (count * size) as u64;
    let report = convert_with(
        &bytes,
        "mp4",
        Container::Mkv,
        &limited(|l| l.max_output_bytes = total),
    )
    .result
    .unwrap();
    assert_eq!(report.packets_copied, count as u64);
    let outcome = convert_with(
        &bytes,
        "mp4",
        Container::Mkv,
        &limited(|l| l.max_output_bytes = total - 1),
    );
    assert_refused_with(
        &outcome,
        "video-output-limit",
        "one byte under the packet total",
    );
}
