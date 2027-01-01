#![cfg(target_os = "linux")]

use crate::common::capped_child::{assert_passed, cap_address_space_above_overhead, pinned_child};
use iqleb_core::subtitle::{parse_srt, parse_vtt};

const CHILD_ENV: &str = "IQLEB_CAPTION_LINE_SPLIT_CHILD";
const UNIT: usize = 4 * 1024 * 1024;
const SLACK: u64 = 8 * 1024 * 1024;

fn line_dense(format: &str, units: usize) -> String {
    let body = "a\n".repeat(units * UNIT / 2);
    match format {
        "vtt" => format!("WEBVTT\n{body}"),
        _ => body,
    }
}

fn in_child(name: &str, format: &str, units: usize) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        let text = std::fs::read_to_string(path).unwrap();
        cap_address_space_above_overhead(2 * (units * UNIT) as u64 + SLACK);
        let _ = match format {
            "vtt" => parse_vtt(&text).map(|_| ()),
            _ => parse_srt(&text).map(|_| ()),
        };
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.txt");
    std::fs::write(&path, line_dense(format, units)).unwrap();
    let output = pinned_child(name).env(CHILD_ENV, &path).output().unwrap();
    assert_passed(name, &output);
}

#[test]
fn srt_retained_memory_is_linear_at_n() {
    in_child(
        "caption_line_split_memory::srt_retained_memory_is_linear_at_n",
        "srt",
        1,
    );
}

#[test]
fn srt_retained_memory_is_linear_at_8n() {
    in_child(
        "caption_line_split_memory::srt_retained_memory_is_linear_at_8n",
        "srt",
        8,
    );
}

#[test]
fn vtt_retained_memory_is_linear_at_n() {
    in_child(
        "caption_line_split_memory::vtt_retained_memory_is_linear_at_n",
        "vtt",
        1,
    );
}

#[test]
fn vtt_retained_memory_is_linear_at_8n() {
    in_child(
        "caption_line_split_memory::vtt_retained_memory_is_linear_at_8n",
        "vtt",
        8,
    );
}
