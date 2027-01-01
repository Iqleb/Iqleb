use iqleb_core::archive::{ArchiveLimits, ArchiveOptions, CHUNK_BYTES};

use super::support::{caps, file, input_in, run_with, TestReader, TestWriter};

fn peak(
    entries: Vec<(iqleb_core::archive::Entry, Vec<u8>)>,
    working_set: usize,
    memory: Option<usize>,
) -> Result<usize, &'static str> {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    let mut reader = TestReader::new("zip", entries);
    reader.working_set = working_set;
    run_with(
        &input,
        &output,
        &mut reader,
        &mut TestWriter::new(caps("tar")),
        &ArchiveOptions::default(),
        &ArchiveLimits {
            memory_bytes: memory,
            ..ArchiveLimits::default()
        },
    )
    .map(|report| report.peak_memory_bytes)
    .map_err(|error| error.kind())
}

#[test]
fn working_memory_does_not_grow_with_entry_size() {
    let small = peak(vec![file("a", &[1; 10])], 0, None).unwrap();
    let large = peak(vec![file("a", &[1; 8 << 20])], 0, None).unwrap();
    assert_eq!(small, large);
    assert!(
        (CHUNK_BYTES..CHUNK_BYTES + 1024).contains(&small),
        "{small}"
    );
}

#[test]
fn working_memory_grows_by_a_bounded_amount_per_entry() {
    let names = |count: usize| (0..count).map(|i| file(&format!("{i:08}"), b"x")).collect();
    let ten = peak(names(10), 0, None).unwrap();
    let thousand = peak(names(1000), 0, None).unwrap();
    assert!((thousand - ten) / 990 <= 128, "{ten} {thousand}");
}

#[test]
fn a_working_set_above_the_budget_refuses_with_the_memory_wording() {
    assert_eq!(
        peak(vec![file("a", b"a")], 1 << 30, Some(1 << 20)),
        Err("archive-needs-memory")
    );
}
