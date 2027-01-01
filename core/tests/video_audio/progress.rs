use iqleb_core::{convert, OutputFormat, Progress};

use super::support::fixture;
use crate::common::options::options_for;

fn progress_of(name: &str, to: OutputFormat) -> Vec<Progress> {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("out.{}", to.extension()));
    let mut seen = Vec::new();
    convert(&fixture(name), &output, &options_for(to), |p| seen.push(p)).unwrap();
    seen
}

#[test]
fn copying_aac_into_m4a_reports_progress_up_to_the_input_size() {
    let seen = progress_of("mp4-h264-aac.mp4", OutputFormat::M4a);
    assert!(!seen.is_empty());
    let total = std::fs::metadata(fixture("mp4-h264-aac.mp4"))
        .unwrap()
        .len();
    assert!(seen.iter().all(|p| p.total_bytes == total));
    assert!(seen.iter().any(|p| p.bytes_read.is_some_and(|b| b > 0)));
}

#[test]
fn decoding_flac_to_wav_reports_the_first_stage_as_the_first_half_of_the_work() {
    let seen = progress_of("mkv-h264-flac.mkv", OutputFormat::Wav);
    let total = seen[0].total_bytes;
    assert_eq!(seen[0].bytes_read, Some(0));
    assert!(seen
        .iter()
        .any(|p| p.bytes_read.is_some_and(|b| b > 0 && b < total / 2)));
    assert_eq!(seen.last().unwrap().bytes_read, Some(total));
}
