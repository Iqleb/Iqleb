use std::ffi::OsString;
use std::path::Path;

use iqleb_core::{default_output_path, Family, InputFormat, OutputFormat};

pub(super) fn shared_pnm_extension(
    input: &Path,
    format: InputFormat,
    to: OutputFormat,
    parts: usize,
) -> Option<OsString> {
    if to != OutputFormat::Pnm || format.family() != Family::Image {
        return None;
    }
    let animates = matches!(
        format,
        InputFormat::Gif | InputFormat::Png | InputFormat::Webp
    );
    match (animates, parts) {
        (true, 2..) => Some("pam".into()),
        (false, 1) => Some(default_output_path(input, to).extension()?.to_os_string()),
        _ => None,
    }
}
