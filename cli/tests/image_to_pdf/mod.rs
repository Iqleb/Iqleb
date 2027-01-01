mod combine;
mod frames;
mod pages;
mod refusals;
mod truncated_jpeg;
mod verify;

use crate::common::{iqleb, stderr_of};
use std::path::{Path, PathBuf};
use std::process::Output;

use iqleb_image::{encode_to_path, DecodedImage, ImageOptions};

pub(crate) fn picture(dir: &Path, name: &str, width: u32, height: u32) -> PathBuf {
    let pixels = [30u8, 120, 200, 255]
        .iter()
        .copied()
        .cycle()
        .take((width * height * 4) as usize)
        .collect();
    let image = DecodedImage::from_rgba8(width, height, pixels).expect("synthesise image");
    let path = dir.join(name);
    encode_to_path(&path, &image, ImageOptions::default()).expect("write test image");
    path
}

pub(crate) fn convert(args: &[&str], inputs: &[&Path]) -> Output {
    iqleb()
        .arg("convert")
        .args(inputs)
        .args(args)
        .output()
        .expect("run iqleb")
}

pub(crate) fn pdf_text(path: &Path) -> String {
    String::from_utf8_lossy(&std::fs::read(path).expect("read PDF")).into_owned()
}

pub(crate) fn page_count(path: &Path) -> usize {
    let text = pdf_text(path);
    let count = text
        .split("/Type /Pages /Kids [")
        .nth(1)
        .and_then(|rest| rest.split("/Count ").nth(1))
        .and_then(|rest| rest.split(' ').next())
        .expect("a page tree");
    count.parse().expect("a page count")
}

pub(crate) fn assert_refused(output: &Output, message: &str) {
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(output));
    assert!(
        stderr_of(output).contains(message),
        "expected '{message}' in: {}",
        stderr_of(output)
    );
}
