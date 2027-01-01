use super::admission::STREAM_STEPS;
use super::list_elements::{LENGTH_STEPS, LIST_COLUMN_STEPS, STREAM_LOOKUP_STEPS};
use super::open_ordered;
use super::stream_sets::DATA_STREAM_STEPS;
use super::stripes::STRIPE_STEPS;
use crate::{convert, ConvertOptions, OutputFormat};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[path = "../../../tests/orc_data_streams/reader_seed.rs"]
mod data_streams;
#[path = "../../../tests/orc_length_scan/reader_seed.rs"]
mod length_scan;
#[path = "../../../tests/orc_list_columns/reader_seed.rs"]
mod list_columns;
#[path = "../../../tests/orc_peak_elements/reader_seed.rs"]
mod peak_elements;
#[path = "../../../tests/orc_stripe_stream_charge/reader_seed.rs"]
pub(super) mod stripe_streams;
#[path = "../../../tests/orc_stripe_scaling/stripes.rs"]
mod stripes;

const ROWS: u64 = 64;

type Steps = Mutex<BTreeMap<PathBuf, usize>>;

pub(super) fn converted_steps(path: &Path, counter: &Steps, rows: Option<usize>) -> usize {
    let output = path.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    counter.lock().unwrap().insert(path.into(), 0);
    let converted = convert(path, &output, &options, |_| {});
    let steps = counter.lock().unwrap()[path];
    if let Some(rows) = rows {
        converted.expect("conversion should succeed");
        let csv = std::fs::read_to_string(output).expect("read CSV");
        assert_eq!(csv.lines().count(), rows + 1);
    }
    steps
}

fn assert_linear(largest: usize, slack: usize, steps_for: impl Fn(&Path, usize) -> usize) {
    let dir = tempfile::tempdir().unwrap();
    let steps = |count: usize| steps_for(&dir.path().join(format!("{count}.orc")), count);
    let (small, large) = (steps(largest / 8), steps(largest));
    assert!(small > 0);
    assert!(
        large <= 8 * small + slack,
        "{largest} took {large} steps, {} took {small}",
        largest / 8
    );
}

#[test]
fn data_stream_check_steps_grow_linearly_from_n_to_8n() {
    assert_linear(2048, 64, |path, columns| {
        data_streams::write_fixed_width_file(path, columns, 5);
        converted_steps(path, &DATA_STREAM_STEPS, None)
    });
}

#[test]
fn length_scan_steps_grow_linearly_from_n_to_8n() {
    assert_linear(4096, 64, |path, stripes| {
        length_scan::write_list_file(path, stripes, ROWS, 0, 5);
        converted_steps(path, &LENGTH_STEPS, Some(stripes * ROWS as usize))
    });
}

#[test]
fn list_column_steps_grow_linearly_from_n_to_8n() {
    assert_linear(2048, 64, |path, lists| {
        list_columns::write_list_tree_file(path, lists, 5);
        LIST_COLUMN_STEPS.with(|steps| steps.set(0));
        let _ = open_ordered(path);
        LIST_COLUMN_STEPS.with(|steps| steps.get())
    });
}

#[test]
fn peak_element_steps_grow_linearly_from_n_to_8n() {
    assert_linear(2048, 64, |path, lists| {
        peak_elements::write_list_stripe_file(path, lists, 5);
        converted_steps(path, &STREAM_LOOKUP_STEPS, None)
    });
}

#[test]
fn stripe_walk_steps_grow_linearly_from_n_to_8n() {
    assert_linear(20_000, 64, |path, stripes| {
        stripes::write_stripes(path, stripes);
        converted_steps(path, &STRIPE_STEPS, Some(stripes))
    });
}

#[test]
fn stripe_footer_and_present_stream_steps_grow_linearly_from_n_to_8n() {
    for present_trailing in [None, Some(0)] {
        assert_linear(4096, 4096, |path, stripes| {
            stripe_streams::write_file(
                path,
                &stripe_streams::Shape {
                    stripes,
                    rows: ROWS,
                    present_trailing,
                    footer_trailing: 0,
                    seed: 5,
                },
            );
            converted_steps(path, &STREAM_STEPS, Some(stripes * ROWS as usize))
        });
    }
}
