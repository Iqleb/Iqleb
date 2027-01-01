pub(super) use crate::common::dirs::names as entries;
use crate::common::error_fields::tag as detail_tag;
use std::path::Path;

pub(super) const LATE_WRITER: &str = "bytes from a concurrent writer";

pub(super) fn assert_write_refused(error: &iqleb_core::IqlebError, tag: &str) {
    assert_eq!(error.kind(), "write-failed", "{error}");
    assert_eq!(detail_tag(error).as_deref(), Some(tag), "{error}");
}

pub(super) fn age(path: &Path) {
    set_modified(
        path,
        std::time::SystemTime::now() - std::time::Duration::from_secs(60),
    );
}

pub(super) fn future(seconds: u64) -> std::time::SystemTime {
    std::time::SystemTime::now() + std::time::Duration::from_secs(seconds)
}

pub(super) fn set_modified(path: &Path, time: std::time::SystemTime) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .expect("open to set the modification time")
        .set_modified(time)
        .expect("set the modification time");
}
