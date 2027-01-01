use std::sync::atomic::{AtomicBool, Ordering};

use iqleb_cli::VerifyLevel;
use iqleb_core::{ConvertReport, OutputFormat};

static VALUES: AtomicBool = AtomicBool::new(false);

pub(crate) fn set(level: Option<VerifyLevel>) {
    VALUES.store(level == Some(VerifyLevel::Values), Ordering::Relaxed);
}

pub(crate) fn values() -> bool {
    VALUES.load(Ordering::Relaxed)
}

pub(crate) fn target_refusal(to: OutputFormat) -> Option<String> {
    let checkable = matches!(to, OutputFormat::Parquet | OutputFormat::Arrow)
        || (to == OutputFormat::Xlsx && crate::convert::split().is_some());
    (values() && !checkable).then(|| {
        "--verify=values can only check Parquet and Arrow IPC output, so nothing was converted. Convert to Parquet or Arrow IPC, or use --verify to check row and column counts.".to_string()
    })
}

pub(crate) fn mark_counts(report: &mut ConvertReport) {
    if report.verification.is_none() {
        report.verification = Some("counts");
    }
}
