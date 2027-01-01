use std::panic::{self, AssertUnwindSafe};

use super::{SafetyCode, SafetyError, WorkControl};

pub(crate) fn contained<T>(
    stage: &'static str,
    control: &WorkControl,
    operation: impl FnOnce() -> Result<T, SafetyError>,
) -> Result<T, SafetyError> {
    control.checkpoint()?;

    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        let _recovered_region = crate::panic_scope::enter();
        operation()
    }))
    .map_err(|_| {
        SafetyError::new(
            SafetyCode::ParserPanic,
            stage,
            "upstream parser panicked inside a contained boundary",
        )
    })?;

    control.checkpoint()?;
    result
}

#[cfg(test)]
mod tests;
