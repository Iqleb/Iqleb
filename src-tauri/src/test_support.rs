use std::ffi::OsString;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use iqleb_core::ConversionCancellation;

use crate::commands::batch::{BatchFileOutcome, BatchSink};
use crate::known_outputs::KnownOutputs;

pub(crate) fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

pub(crate) fn cancelling_after(
    cancel_after: Option<usize>,
    cancellation: &ConversionCancellation,
    convert: impl FnOnce(&BatchSink) -> Vec<BatchFileOutcome>,
) -> Vec<serde_json::Value> {
    if cancel_after == Some(0) {
        cancellation.cancel();
    }
    let finished = AtomicUsize::new(0);
    let sink = BatchSink {
        known: &KnownOutputs::default(),
        cancellation,
        emit: &|_| {
            if Some(finished.fetch_add(1, Ordering::SeqCst) + 1) == cancel_after {
                cancellation.cancel();
            }
        },
    };
    convert(&sink)
        .iter()
        .map(|outcome| serde_json::to_value(outcome).unwrap())
        .collect()
}

#[cfg(windows)]
pub(crate) fn non_unicode_name(prefix: &str, suffix: &str) -> OsString {
    use std::os::windows::ffi::OsStringExt;
    let wide: Vec<u16> = prefix
        .encode_utf16()
        .chain([0xD800])
        .chain(suffix.encode_utf16())
        .collect();
    OsString::from_wide(&wide)
}

#[cfg(unix)]
pub(crate) fn non_unicode_name(prefix: &str, suffix: &str) -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec([prefix.as_bytes(), b"\xE9", suffix.as_bytes()].concat())
}

#[cfg(unix)]
pub(crate) fn allow_writing(dir: &Path, allowed: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if allowed { 0o755 } else { 0o555 };
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(windows)]
pub(crate) fn allow_writing(dir: &Path, allowed: bool) {
    let change = if allowed {
        ["/remove:d", "*S-1-1-0"]
    } else {
        ["/deny", "*S-1-1-0:(WD)"]
    };
    let icacls = std::process::Command::new("icacls")
        .arg(dir)
        .args(change)
        .output()
        .unwrap();
    assert!(icacls.status.success(), "{icacls:?}");
}

#[cfg(unix)]
pub(crate) fn link_folder(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
pub(crate) fn link_folder(link: &Path, target: &Path) {
    let mklink = std::process::Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(mklink.status.success(), "{mklink:?}");
}
