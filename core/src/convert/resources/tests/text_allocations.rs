use super::*;

#[test]
fn parallel_text_allocations_respect_small_cpu_and_memory_budgets() {
    let dir = tempfile::tempdir().unwrap();
    let input = large_file(dir.path(), "large.jsonl");
    for cpu in 1..=8 {
        for memory in [FILE_FLOOR, 1024 * MIB, 2048 * MIB] {
            for output in [OutputFormat::Json, OutputFormat::Parquet] {
                let allocation = Allocation::for_file(&input, output, cpu, memory);
                assert!(allocation.cpu <= cpu);
                assert!(allocation.memory <= memory);
                assert_eq!(
                    allocation.cpu,
                    1 + usize::from(allocation.pipeline_depth > 0)
                        + allocation.text_jobs
                        + allocation.parquet_jobs
                );
                assert_ne!(allocation.text_jobs, 1);
                if cpu < 4 || (output == OutputFormat::Parquet && memory <= 1024 * MIB) {
                    assert_eq!(allocation.text_jobs, 0);
                }
                if cpu >= 4 && memory == 2048 * MIB && (output != OutputFormat::Parquet || cpu >= 5)
                {
                    assert!(allocation.text_jobs >= 2);
                }
            }
        }
    }
    for (cpu, memory, jobs) in [
        (4, 2048 * MIB, (0, 2)),
        (4, 1024 * MIB, (0, 2)),
        (5, 2048 * MIB, (2, 1)),
        (8, 2048 * MIB, (3, 3)),
        (32, 2048 * MIB, (26, 4)),
    ] {
        let allocation = Allocation::for_file(&input, OutputFormat::Parquet, cpu, memory);
        assert_eq!(
            (allocation.text_jobs, allocation.parquet_jobs),
            jobs,
            "{cpu} CPU slots, {} MiB",
            memory / MIB
        );
    }
    for (name, bytes) in [
        ("large.csv.gz", 16 * MIB as u64),
        ("large.parquet", 16 * MIB as u64),
        ("small.csv", 1024),
    ] {
        let path = file(dir.path(), name, bytes);
        let allocation = Allocation::for_file(&path, OutputFormat::Parquet, 4, 2048 * MIB);
        assert_eq!((allocation.text_jobs, allocation.parquet_jobs), (0, 2));
    }
}

#[test]
fn text_to_parquet_keeps_the_sequential_allocation_unless_jsonl_reads_in_parallel() {
    let dir = tempfile::tempdir().unwrap();
    for extension in ["csv", "tsv", "psv", "txt", "jsonl"] {
        let [large, small] = [("large", 16 * MIB as u64), ("small", 1024)]
            .map(|(name, bytes)| file(dir.path(), &format!("{name}.{extension}"), bytes));
        for cpu in 1..=32 {
            for memory in [FILE_FLOOR, 1024 * MIB, 2048 * MIB, 4096 * MIB] {
                let allocation = Allocation::for_file(&large, OutputFormat::Parquet, cpu, memory);
                let budget = format!("{extension} with {cpu} CPU slots and {} MiB", memory / MIB);
                if allocation.text_jobs == 0 {
                    assert_eq!(
                        allocation,
                        Allocation::for_file(&small, OutputFormat::Parquet, cpu, memory),
                        "{budget}"
                    );
                } else {
                    assert_eq!(extension, "jsonl", "{budget}");
                }
            }
        }
    }
}

#[test]
fn parquet_allocations_shrink_to_fit_a_small_budget() {
    let dir = tempfile::tempdir().unwrap();
    let input = large_file(dir.path(), "large.csv");
    for budget in [256 * MIB, 400 * MIB, FILE_FLOOR - 1] {
        let allocation = Allocation::for_file(&input, OutputFormat::Parquet, 8, budget);
        assert_eq!(allocation.memory, budget);
        assert_eq!(allocation.parquet_memory, budget - READER_BYTES);
        assert_eq!((allocation.pipeline_depth, allocation.text_jobs), (0, 0));
    }
    for budget in [FILE_FLOOR, 2048 * MIB] {
        let allocation = Allocation::for_file(&input, OutputFormat::Parquet, 8, budget);
        assert_eq!(allocation.parquet_memory, ENCODE_MEMORY_BYTES);
    }
    let floor = Allocation::for_file(&input, OutputFormat::Parquet, 1, 256 * MIB - 1);
    assert_eq!(floor.memory, 256 * MIB);
    let csv = Allocation::for_file(&input, OutputFormat::Csv, 1, 256 * MIB);
    assert_eq!(csv.memory, READER_BYTES);
    let resources = ResourceArbiter::new(8, 400 * MIB);
    let permit = acquire(&resources, &input, OutputFormat::Parquet).unwrap();
    assert_eq!(resources.usage().memory_bytes, 400 * MIB);
    drop(permit);
    assert_eq!(resources.usage().memory_bytes, 0);
}

#[test]
fn batch_shapes_keep_complete_allocations_within_the_budget() {
    for (files, cpu, memory) in [
        (1, 16, 2048 * MIB),
        (32, 8, 2048 * MIB),
        (4, 8, 3072 * MIB),
        (8, 1, FILE_FLOOR),
    ] {
        let resources = ResourceArbiter::new(cpu, memory);
        let result = resources.map(&(0..files).collect::<Vec<_>>(), cpu, |&index| {
            let permit = acquire(&resources, "data.csv", OutputFormat::Parquet).unwrap();
            assert_eq!(
                permit.allocation.cpu,
                1 + usize::from(permit.allocation.pipeline_depth > 0)
                    + permit.allocation.text_jobs
                    + permit.allocation.parquet_jobs
            );
            index
        });
        assert_eq!(result, (0..files).collect::<Vec<_>>());
        let usage = resources.usage();
        assert_eq!((usage.cpu_slots, usage.memory_bytes), (0, 0));
        assert!(usage.peak_cpu_slots <= cpu);
        assert!(usage.peak_memory_bytes <= memory);
    }
}
