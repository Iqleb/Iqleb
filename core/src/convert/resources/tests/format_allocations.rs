use super::*;

const CSV_FAMILY: [OutputFormat; 3] = [OutputFormat::Csv, OutputFormat::Tsv, OutputFormat::Psv];

#[test]
fn delimited_output_formats_on_the_free_cpu_slots() {
    let dir = tempfile::tempdir().unwrap();
    let input = large_file(dir.path(), "large.parquet");
    for output in CSV_FAMILY {
        for (cpu, jobs) in [(1, 0), (2, 0), (3, 1), (4, 2), (6, 4), (32, 4)] {
            let allocation = Allocation::for_file(&input, output, cpu, 2048 * MIB);
            assert_eq!(allocation.format_jobs, jobs, "{output:?} with {cpu} slots");
            assert_eq!(
                allocation.cpu,
                1 + usize::from(allocation.pipeline_depth > 0) + jobs
            );
        }
    }
}

#[test]
fn format_jobs_are_charged_and_need_free_memory() {
    let dir = tempfile::tempdir().unwrap();
    let input = large_file(dir.path(), "large.parquet");
    let mut seen = [false; 2];
    for memory in (1..=16).map(|step| step * 64 * MIB) {
        let allocation = Allocation::for_file(&input, OutputFormat::Csv, 4, memory);
        let pipeline = match allocation.pipeline_depth {
            0 => 0,
            depth => (depth + 1) * MAX_BATCH_BYTES,
        };
        let formats = usize::from(allocation.format_jobs > 0) * FORMAT_MEMORY_BYTES;
        assert_eq!(allocation.memory, READER_BYTES + pipeline + formats);
        assert!(allocation.memory <= memory.max(READER_BYTES));
        seen[usize::from(allocation.format_jobs > 0)] = true;
    }
    assert_eq!(seen, [true; 2]);
}

#[test]
fn other_outputs_small_inputs_and_parallel_readers_get_no_format_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small.parquet");
    std::fs::write(&small, [0; 1024]).unwrap();
    let allocation = Allocation::for_file(&small, OutputFormat::Csv, 8, 4096 * MIB);
    assert_eq!(allocation.format_jobs, 0);
    let parquet = large_file(dir.path(), "large.parquet");
    let csv = large_file(dir.path(), "large.csv");
    for output in [
        OutputFormat::Json,
        OutputFormat::Parquet,
        OutputFormat::Arrow,
    ] {
        let allocation = Allocation::for_file(&parquet, output, 8, 4096 * MIB);
        assert_eq!(allocation.format_jobs, 0, "{output:?}");
    }
    let allocation = Allocation::for_file(&csv, OutputFormat::Tsv, 8, 4096 * MIB);
    assert!(allocation.text_jobs > 0);
    assert_eq!(allocation.format_jobs, 0);
}
