use super::cut_file::{assert_cut_is_seen, says_content_is_missing};
use super::dirs::names as entries;
use std::cell::RefCell;

use iqleb_core::{convert, inspect, ConvertOptions, ConvertReport, IqlebError, OutputFormat};

pub struct Outcome {
    pub inspected: Result<iqleb_core::Inspection, IqlebError>,
    pub converted: Result<ConvertReport, IqlebError>,
    pub output: Vec<u8>,
}

fn assert_clean(error: &IqlebError) {
    let message = error.to_string();
    assert!(!message.is_empty(), "{error:?}");
    assert!(!message.contains("panic"), "{message}");
}

pub fn run(name: &str, bytes: &[u8], to: OutputFormat) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join(format!("converted.{}", to.extension()));
    let inspected = inspect(&input, None);
    assert_eq!(entries(dir.path()), [name], "inspect left a file behind");
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let converted = convert(&input, &output, &options, |_| {});
    let written = std::fs::read(&output).unwrap_or_default();
    let mut expected = vec![name.to_owned()];
    if converted.is_ok() {
        expected.push(format!("converted.{}", to.extension()));
        expected.sort();
    }
    assert_eq!(entries(dir.path()), expected, "convert left a stray file");
    if let Err(error) = &inspected {
        assert_clean(error);
    }
    if let Err(error) = &converted {
        assert_clean(error);
    }
    Outcome {
        inspected,
        converted,
        output: written,
    }
}

thread_local! {
    static QUIET_WHOLE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn assert_whole_is_quiet(name: &str, whole: &[u8], to: OutputFormat) {
    if QUIET_WHOLE.with_borrow(|quiet| quiet == whole) {
        return;
    }
    let complete = run(name, whole, to).converted;
    assert!(
        !complete.is_ok_and(|report| says_content_is_missing(&report)),
        "{name}"
    );
    QUIET_WHOLE.set(whole.to_vec());
}

pub fn assert_cut(name: &str, whole: &[u8], length: usize, to: OutputFormat) {
    assert_whole_is_quiet(name, whole, to);
    let outcome = run(name, &whole[..length], to);
    let seen = outcome
        .converted
        .as_ref()
        .map_or(true, says_content_is_missing);
    let extension = name.rsplit_once('.').unwrap().1;
    assert_cut_is_seen(extension, whole, length, seen);
}

pub fn refused(name: &str, bytes: &[u8], to: OutputFormat) -> (IqlebError, IqlebError) {
    let outcome = run(name, bytes, to);
    let inspected = outcome
        .inspected
        .err()
        .unwrap_or_else(|| panic!("inspect accepted {name}: {}", bytes.escape_ascii()));
    let converted = outcome
        .converted
        .err()
        .unwrap_or_else(|| panic!("convert accepted {name}: {}", bytes.escape_ascii()));
    (inspected, converted)
}
