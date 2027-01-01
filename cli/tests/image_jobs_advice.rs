use crate::common::{iqleb, stderr_of, write_file};
use crate::image_decoder_budget_bounds::{striped_rgb16, striped_rgb8};
use crate::image_other_decoder_limits::{effective_jobs, write_flat_bmp};
use std::path::PathBuf;
use std::process::Output;

fn convert_batch(inputs: &[PathBuf], to: &str, out: &str, budget_mb: u64) -> Output {
    iqleb()
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .args(["convert", "--overwrite", "--to", to, "--jobs", "4"])
        .arg("--output-dir")
        .arg(inputs[0].parent().unwrap().join(out))
        .args(inputs)
        .output()
        .unwrap()
}

fn advice_at_converts_and_four_less_refuses(inputs: &[PathBuf], to: &str, refused_at: u64) {
    let refused = convert_batch(inputs, to, "refused", refused_at);
    advice_of_converts_and_four_less_refuses(inputs, to, refused_at, &refused);
}

fn advice_of_converts_and_four_less_refuses(
    inputs: &[PathBuf],
    to: &str,
    refused_at: u64,
    refused: &Output,
) {
    let message = stderr_of(refused);
    assert_eq!(refused.status.code(), Some(1), "{message}");
    let advised = advised_budget(&message);
    assert!(advised > refused_at, "{message}");
    let converted = convert_batch(inputs, to, "advised", advised);
    assert!(
        converted.status.success(),
        "{advised}: {}",
        stderr_of(&converted)
    );
    let four_less = convert_batch(inputs, to, "four_less", advised - 4);
    assert_eq!(
        four_less.status.code(),
        Some(1),
        "{}",
        stderr_of(&four_less)
    );
}

fn flat_bmps(dir: &std::path::Path, side: u32) -> Vec<PathBuf> {
    (0..4)
        .map(|n| write_flat_bmp(dir, &format!("flat{n}.bmp"), side, side))
        .collect()
}

#[test]
fn a_batch_its_budget_holds_to_one_job_is_advised_a_budget_the_png_encoder_accepts() {
    let dir = tempfile::tempdir().unwrap();
    advice_at_converts_and_four_less_refuses(&flat_bmps(dir.path(), 8000), "png", 640);
}

#[test]
fn a_batch_that_runs_more_jobs_at_a_larger_budget_is_advised_a_budget_that_converts() {
    let dir = tempfile::tempdir().unwrap();
    advice_at_converts_and_four_less_refuses(&flat_bmps(dir.path(), 11300), "tiff", 1000);
}

#[test]
fn a_decode_refusal_below_the_file_floor_is_advised_what_the_png_encoder_needs() {
    let dir = tempfile::tempdir().unwrap();
    advice_at_converts_and_four_less_refuses(&flat_bmps(dir.path(), 7800), "png", 600);
}

fn copies_of(dir: &std::path::Path, tiff: Vec<u8>) -> Vec<PathBuf> {
    let first = write_file(dir, "striped0.tif", tiff);
    let mut inputs = vec![first.clone()];
    for n in 1..4 {
        let copy = dir.join(format!("striped{n}.tif"));
        std::fs::copy(&first, &copy).unwrap();
        inputs.push(copy);
    }
    inputs
}

#[test]
fn a_tiff_decode_refusal_is_advised_what_the_png_encoder_needs() {
    let dir = tempfile::tempdir().unwrap();
    advice_at_converts_and_four_less_refuses(
        &copies_of(dir.path(), striped_rgb16(5000)),
        "png",
        400,
    );
}

#[test]
fn an_8_bit_tiff_decode_refusal_is_advised_what_the_png_encoder_needs() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = copies_of(dir.path(), striped_rgb8(7000));
    advice_at_converts_and_four_less_refuses(&inputs, "png", 400);
}

#[test]
fn a_tiff_batch_the_png_encoder_refuses_is_advised_a_budget_whose_shares_still_decode() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = copies_of(dir.path(), striped_rgb16(6400));
    let refused = convert_batch(&inputs, "png", "refused", 1000);
    let message = stderr_of(&refused);
    assert!(message.contains("as PNG needs"), "{message}");
    assert!(
        advised_budget(&message) >= 704 * effective_jobs(4),
        "{message}"
    );
    advice_of_converts_and_four_less_refuses(&inputs, "png", 1000, &refused);
}

fn advised_budget(message: &str) -> u64 {
    let (_, tail) = message
        .split_once("IQLEB_MEMORY_BUDGET_MB=")
        .unwrap_or_else(|| panic!("no budget advice: {message}"));
    tail.split_once(" or more").unwrap().0.parse().unwrap()
}

#[test]
fn a_bmp_batch_under_jobs_is_advised_a_budget_that_converts() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = flat_bmps(dir.path(), 8000);
    advice_at_converts_and_four_less_refuses(&inputs, "png", 640 * effective_jobs(4));
}

#[test]
fn a_tiff_batch_under_jobs_is_advised_a_budget_that_converts() {
    let dir = tempfile::tempdir().unwrap();
    advice_at_converts_and_four_less_refuses(
        &copies_of(dir.path(), striped_rgb16(6400)),
        "png",
        640 * effective_jobs(4),
    );
}

#[test]
fn a_batch_the_png_encoder_refuses_is_advised_a_budget_whose_shares_still_decode() {
    let dir = tempfile::tempdir().unwrap();
    advice_at_converts_and_four_less_refuses(&flat_bmps(dir.path(), 9500), "png", 1000);
}
