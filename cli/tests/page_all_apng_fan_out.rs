use crate::common::{iqleb, stderr_of, write_file};
use std::path::{Path, PathBuf};
use std::process::Output;

use crate::gif_encode_memory::zero_png;

fn apng(dir: &Path, side: u32, frames: u32) -> PathBuf {
    write_file(dir, "a.png", zero_png::zero_apng(side, side, frames))
}

fn all_pages(input: &Path, budget_mb: &str, jobs: Option<&str>, out: &Path) -> Output {
    let mut command = iqleb();
    command
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb)
        .args(["convert", "--to", "png", "--page", "all", "--output-dir"])
        .arg(out)
        .arg(input);
    if let Some(jobs) = jobs {
        command.args(["--jobs", jobs]);
    }
    command.output().unwrap()
}

fn outputs(dir: &Path) -> Vec<Vec<u8>> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    names.sort();
    names
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect()
}

#[test]
fn page_all_of_an_apng_that_fits_once_converts_at_the_documented_bound() {
    let dir = tempfile::tempdir().unwrap();
    let input = apng(dir.path(), 4000, 2);
    let output = all_pages(&input, "1536", None, &dir.path().join("out"));
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(outputs(&dir.path().join("out")).len(), 2);
}

#[test]
fn page_all_of_an_apng_past_the_limit_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = apng(dir.path(), 4000, 2);
    let output = all_pages(&input, "600", None, &dir.path().join("out"));
    let message = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{message}");
    assert!(
        message.contains("of working memory, above the 200.0 MiB limit; IQLEB_MEMORY_BUDGET_MB="),
        "{message}"
    );
}

#[test]
fn page_all_of_an_apng_sizes_its_fan_out_by_the_workers_that_fit_the_budget() {
    for (side, frames, budget) in [(4000, 6, "2560"), (3600, 3, "1350")] {
        let dir = tempfile::tempdir().unwrap();
        let input = apng(dir.path(), side, frames);
        let [serial, fanned] = ["1", "4"].map(|jobs| {
            let out = dir.path().join(jobs);
            let output = all_pages(&input, budget, Some(jobs), &out);
            assert!(
                output.status.success(),
                "{side} px, {jobs} jobs: {}",
                stderr_of(&output)
            );
            outputs(&out)
        });
        assert!(serial == fanned, "{side} px");
        assert_eq!(fanned.len(), frames as usize, "{side} px");
    }
}
