use crate::common;
use common::{inspect, schema_of};
use std::path::Path;

pub(super) const SAMPLE: usize = 10_000;

pub(super) fn inspect_reads_past_the_sample() -> bool {
    std::env::var_os("IQLEB_TEXT_PARALLEL_MIN_BYTES").is_none()
}

pub(super) fn schema_types(path: &Path) -> Vec<(String, String)> {
    schema_of(&inspect(path))
}
