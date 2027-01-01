use crate::common::{iqleb, run_on_two, stderr_of, stdout_of};
use std::path::{Path, PathBuf};
use std::process::Output;

const FRAMES: usize = 3;

fn gif(dir: &Path, name: &str) -> PathBuf {
    gif_of(dir, name, FRAMES)
}

pub(crate) fn gif_of(dir: &Path, name: &str, frames: usize) -> PathBuf {
    use image::codecs::gif::GifEncoder;
    use image::{Frame, RgbaImage};

    let path = dir.join(name);
    let mut encoder = GifEncoder::new(std::fs::File::create(&path).unwrap());
    for index in 0..frames {
        let pixel = image::Rgba([index as u8 * 40, 30, 30, 255]);
        encoder
            .encode_frame(Frame::new(RgbaImage::from_pixel(5, 3, pixel)))
            .unwrap();
    }
    drop(encoder);
    path
}

fn tiff(pages: &[(u32, u32, u16)]) -> Vec<u8> {
    let mut bytes = b"II*\0\x08\0\0\0".to_vec();
    for (index, &(width, height, bits)) in pages.iter().enumerate() {
        let data = (width * height * u32::from(bits / 8)) as usize;
        let entries: [(u16, u32); 8] = [
            (256, width),
            (257, height),
            (258, u32::from(bits)),
            (262, 1),
            (273, 0),
            (277, 1),
            (278, height),
            (279, data as u32),
        ];
        let pixels = bytes.len() as u32 + 2 + 12 * entries.len() as u32 + 4;
        bytes.extend((entries.len() as u16).to_le_bytes());
        for (tag, value) in entries {
            let value = if tag == 273 { pixels } else { value };
            let kind: u16 = if matches!(tag, 256 | 257 | 273 | 278 | 279) {
                4
            } else {
                3
            };
            bytes.extend(tag.to_le_bytes());
            bytes.extend(kind.to_le_bytes());
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(value.to_le_bytes());
        }
        let next = if index + 1 == pages.len() {
            0
        } else {
            pixels + data as u32
        };
        bytes.extend(next.to_le_bytes());
        bytes.extend(std::iter::repeat_n(7u8, data));
    }
    bytes
}

fn fan_out(input: &Path, to: &str, ceiling: u64, out: &Path) -> Output {
    iqleb()
        .env("IQLEB_FANOUT_TEST_MAX_OUTPUT_BYTES", ceiling.to_string())
        .args(["convert", "--to", to, "--page", "all", "--overwrite"])
        .arg("--output-dir")
        .arg(out)
        .arg(input)
        .output()
        .unwrap()
}

fn written(out: &Path) -> usize {
    std::fs::read_dir(out).map_or(0, Iterator::count)
}

fn planned(to: &str, frames: u64) -> u64 {
    match to {
        "bmp" => (122 + 20 * 3) * frames,
        _ => 5 * 3 * 4 * frames,
    }
}

const TARGETS: [&str; 6] = ["bmp", "png", "tiff", "webp", "jpeg", "gif"];

#[test]
fn a_total_equal_to_the_ceiling_converts_every_frame() {
    for to in TARGETS {
        let dir = tempfile::tempdir().unwrap();
        let input = gif(dir.path(), "a.gif");
        let out = dir.path().join("od");
        let output = fan_out(&input, to, planned(to, FRAMES as u64), &out);
        assert!(output.status.success(), "{to}: {}", stderr_of(&output));
        assert_eq!(written(&out), FRAMES, "{to}");
    }
}

#[test]
fn a_total_one_byte_over_the_ceiling_is_refused_before_any_file_exists() {
    for to in TARGETS {
        let dir = tempfile::tempdir().unwrap();
        let input = gif(dir.path(), "a.gif");
        let out = dir.path().join("od");
        let output = fan_out(&input, to, planned(to, FRAMES as u64) - 1, &out);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{to}: {}",
            stderr_of(&output)
        );
        let message = stderr_of(&output);
        assert!(
            message.contains("3 frames that would write about"),
            "{message}"
        );
        assert!(
            message.contains(
                "one run writes. Convert one frame at a time (--page N instead of --page all on the command line)"
            ),
            "{message}"
        );
        assert_eq!(stdout_of(&output), "");
        assert!(!out.exists(), "{to}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "{to}");
    }
}

#[test]
fn tiff_pages_are_summed_at_their_own_sizes() {
    let pages = [(4, 3, 8), (6, 2, 16), (5, 5, 8)];
    let total = 4 * 3 + 6 * 2 * 2 + 5 * 5;
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("scan.tiff");
    std::fs::write(&input, tiff(&pages)).unwrap();
    let out = dir.path().join("od");
    let refused = fan_out(&input, "png", total - 1, &out);
    assert_eq!(refused.status.code(), Some(1), "{}", stderr_of(&refused));
    assert!(stderr_of(&refused).contains("3 pages that would write about"));
    assert!(!out.exists());
    let accepted = fan_out(&input, "png", total, &out);
    assert!(accepted.status.success(), "{}", stderr_of(&accepted));
    assert_eq!(written(&out), 3);
}

#[test]
fn a_file_named_with_another_sentence_still_gets_the_byte_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let input = gif(dir.path(), "has 4 frames — more than the 3 outputs.gif");
    let out = dir.path().join("od");
    let output = fan_out(&input, "png", planned("png", FRAMES as u64) - 1, &out);
    let message = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{message}");
    assert!(
        message.contains("3 frames that would write about"),
        "{message}"
    );
    assert!(!out.exists());
}

#[test]
fn a_valid_file_with_trailing_bytes_converts_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let input = gif(dir.path(), "a.gif");
    let mut bytes = std::fs::read(&input).unwrap();
    bytes.extend([0u8; 17]);
    std::fs::write(&input, bytes).unwrap();
    let out = dir.path().join("od");
    let output = fan_out(&input, "png", planned("png", FRAMES as u64), &out);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(written(&out), FRAMES);
}

#[test]
fn an_unreadable_input_keeps_its_old_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("folder.gif");
    std::fs::create_dir(&input).unwrap();
    let out = dir.path().join("od");
    let output = fan_out(&input, "png", 1, &out);
    let message = stderr_of(&output);
    assert!(!output.status.success(), "{message}");
    assert!(!message.contains("would write"), "{message}");
    assert!(!out.exists());
}

#[test]
fn the_default_ceiling_does_not_refuse_a_small_fan_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = gif(dir.path(), "a.gif");
    let out = dir.path().join("od");
    let output = run_on_two(
        &[
            "convert",
            "--to",
            "bmp",
            "--page",
            "all",
            "--overwrite",
            "--output-dir",
        ],
        &out,
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(written(&out), FRAMES);
}

#[test]
fn the_ceiling_applies_to_each_input_of_a_batch() {
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small");
    let large = dir.path().join("large");
    std::fs::create_dir_all(&small).unwrap();
    std::fs::create_dir_all(&large).unwrap();
    let fits = gif_of(&small, "a.gif", FRAMES);
    let over = gif_of(&large, "b.gif", FRAMES + 1);
    let out = dir.path().join("od");
    let output = iqleb()
        .env(
            "IQLEB_FANOUT_TEST_MAX_OUTPUT_BYTES",
            planned("png", FRAMES as u64).to_string(),
        )
        .args(["convert", "--to", "png", "--page", "all", "--overwrite"])
        .arg("--output-dir")
        .arg(&out)
        .args([&fits, &over])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("4 frames that would write about"));
    assert_eq!(written(&out), FRAMES);
}
