use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

mod admission;
mod batch_reading;
mod callback_deadline;
mod concurrent_files;
mod disk;
mod format_allocations;
mod image_charges;
mod refusal_tags;
mod sampled_budget;
mod small_inputs;
mod text_allocations;

fn acquire(
    resources: &ResourceArbiter,
    input: impl AsRef<Path>,
    to: OutputFormat,
) -> Result<Permit<'_>, IqlebError> {
    resources.acquire(input.as_ref(), to, &ConversionCancellation::new())
}

fn acquire_csv(resources: &ResourceArbiter) -> Result<Permit<'_>, IqlebError> {
    acquire(resources, "small.csv", OutputFormat::Csv)
}

fn file(dir: &Path, name: &str, bytes: u64) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::File::create(&path)
        .unwrap()
        .set_len(bytes)
        .unwrap();
    path
}

fn large_file(dir: &Path, name: &str) -> std::path::PathBuf {
    file(dir, name, 16 * MIB as u64)
}

#[test]
fn four_cpu_slots_admit_parallel_text_except_text_to_parquet() {
    let dir = tempfile::tempdir().unwrap();
    for extension in ["csv", "jsonl"] {
        let input = large_file(dir.path(), &format!("large.{extension}"));
        for output in [OutputFormat::Json, OutputFormat::Parquet] {
            let allocation = Allocation::for_file(&input, output, 4, 2048 * MIB);
            let jobs = if output == OutputFormat::Parquet {
                (0, 2)
            } else {
                (2, 0)
            };
            assert_eq!(
                (allocation.text_jobs, allocation.parquet_jobs),
                jobs,
                "{extension} to {output:?}"
            );
            assert_eq!(allocation.cpu, 4);
            assert_eq!(allocation.pipeline_depth, super::super::PIPELINE_DEPTH);
            assert!(allocation.memory <= 2048 * MIB);
        }
    }
}
