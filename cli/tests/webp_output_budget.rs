use crate::common;

use common::{iqleb, stderr_of};
use image::ColorType;
use iqleb_image::guard::webp_encode_bytes;
use std::path::{Path, PathBuf};
use std::process::Output;

fn canvas_png(dir: &Path, width: u32, height: u32) -> PathBuf {
    let path = dir.join("canvas.png");
    let image =
        iqleb_image::DecodedImage::from_dynamic(image::DynamicImage::new_luma8(width, height));
    iqleb_image::encode_to_path(&path, &image, iqleb_image::ImageOptions::default()).unwrap();
    path
}

fn to_webp(input: &Path, budget_mb: u64) -> Output {
    iqleb()
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .args(["convert", "--overwrite", "-o"])
        .arg(input.with_extension("webp"))
        .arg(input)
        .output()
        .unwrap()
}

#[test]
fn a_webp_conversion_converts_at_its_charge_and_is_refused_one_mebibyte_below() {
    let dir = tempfile::tempdir().unwrap();
    let input = canvas_png(dir.path(), 4096, 4096);
    let charge = webp_encode_bytes(ColorType::L8, 4096, 4096, 1);
    assert_eq!(charge, 144 * 1024 * 1024);
    let refused = to_webp(&input, 143);
    let message = stderr_of(&refused);
    assert!(!refused.status.success(), "{message}");
    assert!(
        message.contains(
            "writing a 4096×4096 L8 image as WebP needs 144.0 MiB of working memory, above the \
             143.0 MiB limit; IQLEB_MEMORY_BUDGET_MB=144 or more would allow it"
        ),
        "{message}"
    );
    assert!(!input.with_extension("webp").exists());
    let allowed = to_webp(&input, 144);
    assert!(allowed.status.success(), "{}", stderr_of(&allowed));
    assert!(input.with_extension("webp").is_file());
}

#[test]
fn a_png_conversion_of_the_same_image_is_not_held_to_the_webp_charge() {
    let dir = tempfile::tempdir().unwrap();
    let input = canvas_png(dir.path(), 4096, 4096);
    let converted = iqleb()
        .env("IQLEB_MEMORY_BUDGET_MB", "143")
        .args(["convert", "--overwrite", "-o"])
        .arg(dir.path().join("again.bmp"))
        .arg(&input)
        .output()
        .unwrap();
    assert!(converted.status.success(), "{}", stderr_of(&converted));
}

#[cfg(target_os = "linux")]
fn to_webp_with_address_space(input: &Path, kilobytes: u64) -> Output {
    let program = iqleb();
    std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("ulimit -v {kilobytes}; exec \"$0\" \"$@\""))
        .arg(program.get_program())
        .args(["convert", "--overwrite", "-o"])
        .arg(input.with_extension("webp"))
        .arg(input)
        .output()
        .unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn a_cut_address_space_refuses_a_webp_conversion_cleanly_and_the_advised_value_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = canvas_png(dir.path(), 4096, 4096);
    let charge = webp_encode_bytes(ColorType::L8, 4096, 4096, 1);
    let allowance = iqleb_image::guard::webp_output_allowance_bytes(ColorType::L8, 4096, 4096);
    let mib = 1024 * 1024;
    let advised_kilobytes = (charge + allowance + 256 * mib) / 1024;
    let refused = to_webp_with_address_space(&input, advised_kilobytes - 1);
    let message = stderr_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{message}");
    assert!(
        message.contains(&format!(
            "; raising the address-space limit (ulimit -v) to {advised_kilobytes} KiB or more would allow it"
        )),
        "{message}"
    );
    assert!(!input.with_extension("webp").exists());
    let allowed = to_webp_with_address_space(&input, advised_kilobytes);
    assert!(allowed.status.success(), "{}", stderr_of(&allowed));
    assert!(input.with_extension("webp").is_file());
}
