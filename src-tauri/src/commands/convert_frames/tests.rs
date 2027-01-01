use iqleb_core::{ConversionCancellation, OutputFormat};

use super::*;
use crate::inputs::plan_sheet_outputs;
use crate::test_support::{cancelling_after, file_names};

mod byte_ceiling;

#[path = "../../../../iqleb-image/tests/support/tiff_walk_fixtures.rs"]
mod walk_fixtures;

const IMAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/icons/32x32.png");

fn convert_image(
    frames: usize,
    cancel_after: Option<usize>,
) -> (Vec<serde_json::Value>, Vec<String>) {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("anim.png");
    std::fs::copy(IMAGE, &image).expect("copy image");
    let labels: Vec<String> = (1..=frames).map(|i| i.to_string()).collect();
    let planned: Vec<_> = plan_sheet_outputs(&image, &labels, OutputFormat::Jpeg)
        .expect("plan outputs")
        .into_iter()
        .map(|(label, output)| (0, label, output))
        .collect();
    let template = ConvertOptions {
        to: OutputFormat::Jpeg,
        ..ConvertOptions::default()
    };
    let outcomes = cancelling_after(cancel_after, &ConversionCancellation::new(), |sink| {
        convert_planned(&image, &planned, 1, &template, sink)
    });
    drop(planned);
    (outcomes, file_names(dir.path()))
}

#[test]
fn a_run_cancelled_before_it_starts_converts_no_frame_and_writes_no_file() {
    let (outcomes, files) = convert_image(3, Some(0));
    assert_eq!(outcomes.len(), 3);
    for outcome in &outcomes {
        assert_eq!(outcome["ok"], false, "{outcome}");
        assert_eq!(outcome["error"]["kind"], "cancelled", "{outcome}");
        assert_eq!(outcome["error"]["fields"]["stage"], "queue", "{outcome}");
    }
    assert_eq!(files, ["anim.png"]);
}

#[test]
fn cancelling_after_one_frame_keeps_its_output_and_cancels_the_rest() {
    let (outcomes, files) = convert_image(3, Some(1));
    assert_eq!(outcomes[0]["ok"], true, "{}", outcomes[0]);
    for outcome in &outcomes[1..] {
        assert_eq!(outcome["error"]["kind"], "cancelled", "{outcome}");
    }
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files.contains(&"anim.png".to_owned()));
}

fn gif_of(frames: usize) -> Vec<u8> {
    let mut data = b"GIF89a".to_vec();
    data.extend_from_slice(&[16, 0, 16, 0, 0x81, 0, 0]);
    data.extend_from_slice(&[0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 255, 0]);
    data.extend_from_slice(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00");
    for index in 0..frames {
        data.extend_from_slice(&[0x21, 0xf9, 0x04, 0, 5, 0, 0, 0]);
        data.extend_from_slice(&[0x2c, (index % 16) as u8, 0, 0, 0, 1, 0, 1, 0, 0]);
        data.extend_from_slice(&[0x02, 0x02, 0x44, 0x01, 0x00]);
    }
    data.push(0x3b);
    data
}

#[test]
fn a_gif_over_the_ceiling_is_refused_before_any_reservation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("a.gif");
    std::fs::write(&image, gif_of(10_001)).expect("write gif");
    let _guard = crate::commands::FD_HEAVY_TESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let error = plan_frames(&image, OutputFormat::Png, &Default::default())
        .map(|planned| planned.len())
        .expect_err("refused");
    assert_eq!(error.kind, "fanout-over-ceiling");
    assert_eq!(error.fields["count"], "10001");
    assert_eq!(error.fields["ceiling"], "10000");
    assert_eq!(error.fields["unit"], "frame");
    assert_eq!(file_names(dir.path()), ["a.gif"]);
}

#[test]
fn a_gif_at_the_ceiling_converts_every_frame() {
    let _guard = crate::commands::FD_HEAVY_TESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("a.gif");
    std::fs::write(&image, gif_of(10_000)).expect("write gif");
    let planned = plan_frames(&image, OutputFormat::Png, &Default::default()).expect("planned");
    assert_eq!(planned.len(), 10_000);
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    let sink = BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|_| {},
    };
    let template = ConvertOptions {
        to: OutputFormat::Png,
        ..ConvertOptions::default()
    };
    let outcomes = convert_planned(&image, &planned, 4, &template, &sink);
    drop(planned);
    assert!(outcomes.iter().all(BatchFileOutcome::converted));
    assert_eq!(file_names(dir.path()).len(), 10_001);
}

#[test]
fn planning_the_frames_of_a_folder_named_like_an_image_is_refused_as_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("x.gif");
    std::fs::create_dir(&path).expect("create folder");

    let error = plan_frames(&path, OutputFormat::Jpeg, &Default::default())
        .map(drop)
        .expect_err("folder");

    crate::inputs::folder_tests::assert_folder_refusal(&error, &path);
}

#[test]
fn a_refused_walk_refuses_every_remaining_frame() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("pages.tif");
    std::fs::write(&image, walk_fixtures::heavy_tiff()).expect("write tiff");
    let _guard = crate::commands::FD_HEAVY_TESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let planned = plan_frames(&image, OutputFormat::Png, &Default::default()).expect("plan");
    let template = ConvertOptions {
        to: OutputFormat::Png,
        ..ConvertOptions::default()
    };
    let outcomes = cancelling_after(None, &ConversionCancellation::new(), |sink| {
        convert_planned(&image, &planned, 4, &template, sink)
    });
    drop(planned);
    let converted: Vec<bool> = outcomes
        .iter()
        .map(|outcome| outcome["ok"] == true)
        .collect();
    let read = converted.iter().take_while(|ok| **ok).count();
    assert_eq!(converted.len(), walk_fixtures::HEAVY_PAGES);
    assert!(read > 0 && read < converted.len(), "{outcomes:?}");
    assert!(!converted[read..].contains(&true), "{outcomes:?}");
    assert_eq!(file_names(dir.path()).len(), read + 1);
}
