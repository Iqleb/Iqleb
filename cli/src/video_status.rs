use std::path::Path;
use std::time::Duration;

use iqleb_core::video::SystemDiskSpace;

use crate::output::diagnostic;

const MIN_FRACTION: f64 = 0.02;
const MIN_ELAPSED: Duration = Duration::from_secs(2);

fn clock(seconds: u64) -> String {
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s:02}s"),
        (h, m, _) => format!("{h}h {m:02}m"),
    }
}

pub(crate) fn progress_line(fraction: Option<f64>, elapsed: Duration) -> String {
    let Some(fraction) = fraction else {
        return "copying streams…".to_owned();
    };
    let percent = format!("copying streams · {:.0}%", fraction * 100.0);
    if fraction < MIN_FRACTION || elapsed < MIN_ELAPSED || fraction >= 1.0 {
        return percent;
    }
    let left = elapsed.as_secs_f64() * (1.0 - fraction) / fraction;
    format!("{percent} · about {} left", clock(left.ceil() as u64))
}

pub(crate) fn announce_warnings(input: &Path, output: &Path) {
    let Ok(metadata) = std::fs::metadata(input) else {
        return;
    };
    for warning in iqleb_core::video::warnings(metadata.len(), output, &SystemDiskSpace) {
        diagnostic(format_args!("warning: {warning}"));
    }
}

#[cfg(test)]
mod tests;
