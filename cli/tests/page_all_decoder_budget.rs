use crate::common::{iqleb, stderr_of, write_file};
use std::path::{Path, PathBuf};

use crate::images_support::animation_fixtures as fixture;

fn gif(dir: &Path, side: u16) -> PathBuf {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend(side.to_le_bytes());
    bytes.extend(side.to_le_bytes());
    bytes.extend([0xf0, 0, 0, 0, 0, 0, 255, 255, 255]);
    for index in 0..2u16 {
        bytes.extend([0x21, 0xf9, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x2c]);
        bytes.extend(index.to_le_bytes());
        bytes.extend([0, 0, 1, 0, 1, 0, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00]);
    }
    bytes.push(0x3b);
    write_file(dir, "a.gif", bytes)
}

fn apng(dir: &Path, side: u32) -> PathBuf {
    let frames: [fixture::ApngFrame; 2] = [
        ([0, 0, side, side], 0, 0, [200, 40, 40, 255]),
        ([1, 0, 1, 1], 0, 0, [200, 40, 40, 255]),
    ];
    write_file(
        dir,
        "a.png",
        fixture::apng_with_disposals(side, side, &frames),
    )
}

fn webp(dir: &Path, canvas: u32) -> PathBuf {
    let frames = vec![(0, 0, 1, [200, 40, 40, 255], 0); 2];
    write_file(dir, "a.webp", fixture::webp(canvas, true, &frames))
}

#[test]
fn page_all_of_an_animation_follows_a_lowered_budget() {
    let dir = tempfile::tempdir().unwrap();
    for (input, to) in [
        (apng(dir.path(), 2000), "tiff"),
        (apng(dir.path(), 2000), "pdf"),
        (webp(dir.path(), 3000), "tiff"),
        (gif(dir.path(), 4000), "tiff"),
    ] {
        let output = iqleb()
            .env("IQLEB_MEMORY_BUDGET_MB", "150")
            .args(["convert", "--to", to, "--page", "all", "--output-dir"])
            .arg(dir.path().join("out"))
            .arg(&input)
            .output()
            .unwrap();
        let message = format!("{} to {to}: {}", input.display(), stderr_of(&output));
        assert_eq!(output.status.code(), Some(1), "{message}");
        assert!(
            message
                .contains("of working memory, above the 50.0 MiB limit; IQLEB_MEMORY_BUDGET_MB="),
            "{message}"
        );
    }
}
