use iqleb_core::ConvertOptions;
use tempfile::TempDir;

use super::{fixture_copy, sweep_offered, Refusals};

fn check(name: &str) {
    let dir = TempDir::new().unwrap();
    let input = fixture_copy(dir.path(), name);
    let sweep = sweep_offered(&input, &ConvertOptions::default(), Refusals::Allowed);
    println!("{name}: {sweep:?}");
}

#[test]
fn mp4_routes_clean_up() {
    check("video/mp4-h264-aac.mp4");
}

#[test]
fn fragmented_mp4_routes_clean_up() {
    check("video/mp4-fragmented.mp4");
}

#[test]
fn mov_routes_clean_up() {
    check("video/mov-mpeg4-alac.mov");
}

#[test]
fn m4v_routes_clean_up() {
    check("video/itunes-h264-aac.m4v");
}

#[test]
fn three_gp_routes_clean_up() {
    check("video/phone-h263-amr.3gp");
}

#[test]
fn three_g2_routes_clean_up() {
    check("video/phone-mpeg4-aac.3g2");
}

#[test]
fn mkv_routes_clean_up() {
    check("video/mkv-h264-flac.mkv");
}

#[test]
fn webm_routes_clean_up() {
    check("video/webm-vp8-vorbis.webm");
}

#[test]
fn mpeg_ts_routes_clean_up() {
    check("video/ts-h264-aac-adts.ts");
}

#[test]
fn mpeg_ps_routes_clean_up() {
    check("video/mpg-mpeg2-mp2.mpg");
}
