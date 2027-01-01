use crate::support::{assert_all_deterministic, assert_all_same_bytes, fixture};
use iqleb_core::{ConvertOptions, OutputFormat};

fn captions_are_deterministic(to: OutputFormat, names: &[&str]) {
    let inputs: Vec<_> = names
        .iter()
        .map(|name| fixture(&format!("captions/{name}")))
        .collect();
    assert_all_deterministic(&inputs, to);
}

#[test]
fn srt_writer_is_deterministic() {
    captions_are_deterministic(OutputFormat::Srt, &["features.vtt", "aegisub.ass"]);
}

#[test]
fn vtt_writer_is_deterministic() {
    captions_are_deterministic(OutputFormat::Vtt, &["basic.srt", "aegisub.ass"]);
}

#[test]
fn ass_writer_is_deterministic() {
    captions_are_deterministic(OutputFormat::Ass, &["basic.srt", "legacy.ssa"]);
}

#[test]
fn ssa_writer_is_deterministic() {
    captions_are_deterministic(OutputFormat::Ssa, &["basic.srt", "aegisub.ass"]);
}

#[test]
fn lrc_writer_is_deterministic() {
    captions_are_deterministic(OutputFormat::Lrc, &["basic.srt", "features.vtt"]);
}

#[test]
fn ttml_writer_is_deterministic() {
    captions_are_deterministic(OutputFormat::Ttml, &["basic.srt", "features.vtt"]);
}

#[test]
fn sbv_writer_is_deterministic() {
    captions_are_deterministic(OutputFormat::Sbv, &["basic.srt", "features.vtt"]);
}

#[test]
fn microdvd_writer_is_deterministic() {
    let cases = ["basic.srt", "features.vtt"].map(|name| {
        let options = ConvertOptions {
            to: OutputFormat::MicroDvd,
            frame_rate: Some(25.0),
            ..Default::default()
        };
        (fixture(&format!("captions/{name}")), options)
    });
    assert_all_same_bytes(&cases);
}
