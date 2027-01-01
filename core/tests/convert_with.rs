use crate::common::options::options_for as options;
use std::path::{Path, PathBuf};

use iqleb_core::{
    convert, convert_on_existing, convert_with, ConversionCancellation, OnExisting, OutputFormat,
    ResourceArbiter,
};
use tempfile::TempDir;

const KEPT: &str = "the destination the caller already had";

fn orders(dir: &Path) -> PathBuf {
    let input = dir.join("orders.csv");
    std::fs::write(&input, "id,name\n1,ada\n2,grace\n").unwrap();
    input
}

fn arbiter() -> ResourceArbiter {
    ResourceArbiter::new(1, 640 * 1024 * 1024)
}

#[test]
fn it_writes_what_convert_writes() {
    let dir = TempDir::new().unwrap();
    let input = orders(dir.path());
    let plain = dir.path().join("plain.json");
    let with = dir.path().join("with.json");
    let options = options(OutputFormat::Json);

    let expected = convert(&input, &plain, &options, |_| {}).unwrap();
    let report = convert_with(
        &input,
        &with,
        &options,
        OnExisting::Replace,
        &arbiter(),
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap();

    assert_eq!(report.rows, expected.rows);
    assert_eq!(
        std::fs::read(&with).unwrap(),
        std::fs::read(&plain).unwrap()
    );
}

#[test]
fn the_callers_token_cancels_a_conversion_under_the_callers_arbiter() {
    let dir = TempDir::new().unwrap();
    let input = orders(dir.path());
    let output = dir.path().join("orders.json");
    std::fs::write(&output, KEPT).unwrap();

    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();
    let error = convert_with(
        &input,
        &output,
        &options(OutputFormat::Json),
        OnExisting::Replace,
        &arbiter(),
        &cancellation,
        move |_| from_callback.cancel(),
    )
    .expect_err("a cancelled conversion must not report success");

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), KEPT);
}

#[test]
fn preserve_refuses_an_existing_destination_as_convert_on_existing_does() {
    let dir = TempDir::new().unwrap();
    let input = orders(dir.path());
    let output = dir.path().join("orders.json");
    std::fs::write(&output, KEPT).unwrap();
    let options = options(OutputFormat::Json);
    let cancellation = ConversionCancellation::new();

    let expected = convert_on_existing(
        &input,
        &output,
        &options,
        OnExisting::Preserve,
        &cancellation,
        |_| {},
    )
    .expect_err("Preserve must not replace the destination");
    let error = convert_with(
        &input,
        &output,
        &options,
        OnExisting::Preserve,
        &arbiter(),
        &cancellation,
        |_| {},
    )
    .expect_err("Preserve must not replace the destination");

    assert_eq!(error.kind(), expected.kind());
    assert_eq!(error.to_string(), expected.to_string());
    assert_eq!(std::fs::read_to_string(&output).unwrap(), KEPT);
}

#[test]
fn the_permit_comes_from_the_callers_arbiter() {
    let dir = TempDir::new().unwrap();
    let input = orders(dir.path());
    let resources = arbiter();
    let options = options(OutputFormat::Json);
    let cancellation = ConversionCancellation::new();

    convert_with(
        &input,
        &dir.path().join("parent.json"),
        &options,
        OnExisting::Replace,
        &resources,
        &cancellation,
        |_| {
            std::thread::scope(|scope| {
                let child = scope.spawn(|| {
                    convert_with(
                        &input,
                        &dir.path().join("child.json"),
                        &options,
                        OnExisting::Replace,
                        &resources,
                        &cancellation,
                        |_| {},
                    )
                });
                assert_eq!(child.join().unwrap().unwrap_err().kind(), "needs-memory");
            });
        },
    )
    .unwrap();
}
