use iqleb_core::{
    convert_with_cancellation, ConversionCancellation, ConvertOptions, IqlebError, OutputFormat,
};

use super::support::fixture;
use crate::common::dirs::names;

const INPUTS: [(&str, &str, &[OutputFormat]); 9] = [
    (
        "latin.ttf",
        "ttf",
        &[OutputFormat::Woff, OutputFormat::Woff2],
    ),
    ("cff.otf", "otf", &[OutputFormat::Woff, OutputFormat::Woff2]),
    (
        "latin.fonttools.woff",
        "woff",
        &[OutputFormat::Ttf, OutputFormat::Woff2],
    ),
    (
        "latin.fonttools.woff2",
        "woff2",
        &[OutputFormat::Ttf, OutputFormat::Woff],
    ),
    ("metadata.woff", "woff", &[OutputFormat::Ttf]),
    ("metadata.woff2", "woff2", &[OutputFormat::Ttf]),
    (
        "latin.eot",
        "eot",
        &[OutputFormat::Ttf, OutputFormat::Woff2],
    ),
    (
        "cjk-pair.ttc",
        "ttc",
        &[OutputFormat::Ttf, OutputFormat::Woff2],
    ),
    ("cff-pair.otc", "otc", &[OutputFormat::Otf]),
];

const STAGES: [&str; 4] = ["decode", "transform", "encode", "commit"];

fn cancel_at_report(
    name: &str,
    extension: &str,
    to: OutputFormat,
    at: usize,
    cancellation: &ConversionCancellation,
) -> (Result<(), IqlebError>, Vec<String>, usize) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("in.{extension}"));
    std::fs::write(&input, fixture(name)).unwrap();
    let output = dir.path().join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    let mut reports = 0;
    let result = convert_with_cancellation(&input, &output, &options, cancellation, |_| {
        if reports == at {
            cancellation.cancel();
        }
        reports += 1;
    });
    (result.map(|_| ()), names(dir.path()), reports)
}

#[test]
fn a_cancelled_font_conversion_publishes_nothing_and_leaves_no_staging_file() {
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    for (name, extension, targets) in INPUTS {
        for to in targets {
            let (result, left, _) =
                cancel_at_report(name, extension, *to, usize::MAX, &cancellation);
            assert_eq!(result.unwrap_err().kind(), "cancelled", "{name} to {to:?}");
            assert_eq!(left, [format!("in.{extension}")], "{name} to {to:?}");
        }
    }
}

#[test]
fn cancelling_at_each_stage_boundary_stops_at_that_stage_and_leaves_no_output() {
    for (name, extension, targets) in INPUTS {
        for to in targets {
            for (at, stage) in STAGES.iter().enumerate() {
                let (result, left, _) =
                    cancel_at_report(name, extension, *to, at, &ConversionCancellation::new());
                match result {
                    Err(IqlebError::Cancelled { stage: found, .. }) => {
                        assert_eq!(found, *stage, "{name} to {to:?} at {at}")
                    }
                    other => panic!("{name} to {to:?} at {at}: {other:?}"),
                }
                assert_eq!(
                    left,
                    [format!("in.{extension}")],
                    "{name} to {to:?} at {at}"
                );
            }
        }
    }
}

#[test]
fn a_font_conversion_reports_every_stage_and_the_last_report_follows_the_commit() {
    for (name, extension, targets) in INPUTS {
        for to in targets {
            let (result, left, reports) = cancel_at_report(
                name,
                extension,
                *to,
                usize::MAX,
                &ConversionCancellation::new(),
            );
            result.unwrap();
            assert_eq!(reports, STAGES.len() + 1, "{name} to {to:?}");
            assert_eq!(left.len(), 2, "{name} to {to:?}: {left:?}");
        }
    }
}

#[test]
fn a_cancel_raised_by_the_final_report_cannot_undo_the_published_output() {
    let (result, left, _) = cancel_at_report(
        "latin.ttf",
        "ttf",
        OutputFormat::Woff2,
        STAGES.len(),
        &ConversionCancellation::new(),
    );
    result.unwrap();
    assert_eq!(left.len(), 2, "{left:?}");
}
