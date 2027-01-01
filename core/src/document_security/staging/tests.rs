use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::time::{Duration, Instant};

use super::*;
use crate::document_security::{CancellationToken, WorkControl};

#[test]
fn allows_only_simple_staged_leaf_names() {
    let staging = PrivateStaging::new().expect("staging");
    assert!(staging.output_path("output-1.bin").is_ok());

    for leaf in [
        "",
        ".",
        "..",
        "nested/output",
        r"nested\\output",
        "C:output",
        "nul\0",
    ] {
        assert_eq!(
            staging
                .output_path(leaf)
                .expect_err("unsafe name must refuse")
                .code(),
            SafetyCode::UnsafePath,
            "{leaf:?}"
        );
    }
}

#[test]
fn staged_outputs_are_fresh_and_cleanup_after_success() {
    let removed_path;
    {
        let staging = PrivateStaging::new().expect("staging");
        removed_path = staging.path().to_path_buf();
        let mut output = staging.create_output("result.pdf").expect("fresh output");
        output.write_all(b"staged").expect("write");
        assert!(staging.create_output("result.pdf").is_err());
        assert!(removed_path.join("result.pdf").exists());
    }

    assert!(
        !removed_path.exists(),
        "TempDir must remove success staging"
    );
}

#[test]
fn cleanup_runs_during_panic_unwinding() {
    let removed_path = std::cell::RefCell::new(None);
    let caught = panic::catch_unwind(AssertUnwindSafe(|| {
        let staging = PrivateStaging::new().expect("staging");
        *removed_path.borrow_mut() = Some(staging.path().to_path_buf());
        staging.create_output("partial.bin").expect("output");
        panic!("simulated parser panic");
    }));

    assert!(caught.is_err());
    assert!(
        !removed_path
            .borrow()
            .as_ref()
            .expect("recorded path")
            .exists(),
        "TempDir must remove panic staging"
    );
}

#[test]
fn cleanup_runs_after_error_cancellation_and_timeout() {
    let error_path = staged_path_after(|| {
        Err(SafetyError::new(
            SafetyCode::Malformed,
            "test",
            "simulated error",
        ))
    });
    assert!(!error_path.exists(), "error staging cleanup");

    let cancellation = CancellationToken::new();
    cancellation.cancel();
    let cancellation_path =
        staged_path_after(|| WorkControl::without_deadline(cancellation).checkpoint());
    assert!(!cancellation_path.exists(), "cancelled staging cleanup");

    let expired = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .expect("past instant");
    let timeout_path = staged_path_after(|| {
        WorkControl::new(CancellationToken::new(), Some(expired)).checkpoint()
    });
    assert!(!timeout_path.exists(), "timed out staging cleanup");
}

fn staged_path_after(operation: impl FnOnce() -> Result<(), SafetyError>) -> PathBuf {
    let recorded_path = std::cell::RefCell::new(None);
    let result = {
        let staging = PrivateStaging::new().expect("staging");
        *recorded_path.borrow_mut() = Some(staging.path().to_path_buf());
        staging.create_output("partial.bin").expect("output");
        operation()
    };
    assert!(
        result.is_err(),
        "the staging operation must return its error"
    );
    recorded_path.into_inner().expect("recorded staging path")
}
