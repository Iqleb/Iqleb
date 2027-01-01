use crate::common::{run_on_two, stderr_of};
use std::path::{Path, PathBuf};
use std::process::Output;

use crate::images_support::animation_fixtures as fixture;

const TARGETS: [&str; 6] = ["bmp", "png", "tiff", "webp", "jpeg", "gif"];
const FRAMES: u32 = 10_000;
const OVER: (u32, u32) = (11, 9091);
const AT: (u32, u32) = (400, 250);

fn gif(dir: &Path, (width, height): (u32, u32), frames: u32) -> PathBuf {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend((width as u16).to_le_bytes());
    bytes.extend((height as u16).to_le_bytes());
    bytes.extend([0xf0, 0, 0, 0, 0, 0, 255, 255, 255]);
    for index in 0..frames {
        bytes.extend([0x21, 0xf9, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x2c]);
        bytes.extend(((index % width) as u16).to_le_bytes());
        bytes.extend([0, 0, 1, 0, 1, 0, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00]);
    }
    bytes.push(0x3b);
    let path = dir.join("a.gif");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn apng(dir: &Path, (width, height): (u32, u32), frames: u32) -> PathBuf {
    let rects: Vec<fixture::ApngFrame> = (0..frames)
        .map(|index| {
            let rect = if index == 0 {
                [0, 0, width, height]
            } else {
                [index % width, 0, 1, 1]
            };
            (rect, 0, 0, [200, 40, 40, 255])
        })
        .collect();
    let path = dir.join("a.png");
    std::fs::write(&path, fixture::apng_with_disposals(width, height, &rects)).unwrap();
    path
}

fn webp(dir: &Path, canvas: u32, frames: u32) -> PathBuf {
    let rects = vec![(0, 0, 1, [200, 40, 40, 255], 0); frames as usize];
    let path = dir.join("a.webp");
    std::fs::write(&path, fixture::webp(canvas, true, &rects)).unwrap();
    path
}

fn fan_out(input: &Path, to: &str, out: &Path) -> Output {
    run_on_two(
        &["convert", "--to", to, "--page", "all", "--output-dir"],
        out,
        input,
    )
}

fn refused_over_the_ceiling(make: impl Fn(&Path) -> PathBuf + Sync) {
    std::thread::scope(|scope| {
        for to in TARGETS {
            let make = &make;
            scope.spawn(move || {
                let dir = tempfile::tempdir().unwrap();
                let input = make(dir.path());
                let out = dir.path().join("od");
                let output = fan_out(&input, to, &out);
                let message = stderr_of(&output);
                assert_eq!(output.status.code(), Some(1), "{to}: {message}");
                assert!(message.contains("pixel copies"), "{to}: {message}");
                assert!(message.contains("1000000000 ceiling"), "{to}: {message}");
                assert!(
                    message.contains(&input.file_name().unwrap().to_string_lossy().to_string()),
                    "{to}: {message}"
                );
                assert!(!out.exists(), "{to}: {} files written", count(&out));
            });
        }
    });
}

fn count(out: &Path) -> usize {
    std::fs::read_dir(out).map_or(0, Iterator::count)
}

#[test]
fn a_gif_over_the_animation_ceiling_is_refused_before_any_file_is_written() {
    refused_over_the_ceiling(|dir| gif(dir, OVER, FRAMES));
}

#[test]
fn an_apng_over_the_animation_ceiling_is_refused_before_any_file_is_written() {
    refused_over_the_ceiling(|dir| apng(dir, OVER, FRAMES));
}

#[test]
fn an_animated_webp_over_the_animation_ceiling_is_refused_before_any_file_is_written() {
    refused_over_the_ceiling(|dir| webp(dir, 317, FRAMES));
}

#[test]
fn a_gif_at_the_animation_ceiling_still_converts_every_frame() {
    let dir = tempfile::tempdir().unwrap();
    let input = gif(dir.path(), AT, FRAMES);
    let out = dir.path().join("od");
    let output = fan_out(&input, "png", &out);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(count(&out), FRAMES as usize);
}

#[test]
fn a_single_page_of_a_gif_over_the_ceiling_converts_when_it_is_below_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = gif(dir.path(), OVER, FRAMES);
    let output = run_on_two(
        &["convert", "--to", "png", "--page", "0", "--output-dir"],
        dir.path().join("od"),
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(count(&dir.path().join("od")), 1);
}
