use super::support::*;
use super::*;
use crate::document_security::CancellationToken;
use std::time::Instant;

fn pairs_file(index: &[(u64, u64)], entries: usize) -> Vec<u8> {
    let stream = object_stream(OBJECT_STREAM, &tree_members(), false);
    let rows: Vec<[u64; 3]> = (0..entries).map(|_| [1, 0, 0]).collect();
    let xref = xref_stream_raw(XREF_STREAM, [1, 3, 2], index, &rows, false);
    assemble_with_xref("Hello", &stream, &xref)
}

fn check_cost(data: &[u8]) -> u64 {
    let control = WorkControl::default();
    let passes = |limit: u64, check: bool| {
        let mut limits = ProcessingLimits::default().pdf;
        limits.max_retained_bytes = limit;
        let mut budget = PdfBudget::new(limits, &control);
        let Ok(objects) = scan_objects(data, &mut budget, &control) else {
            return false;
        };
        let Ok(streams) = decode_object_streams(&objects, data.len() as u64, &mut budget, &control)
        else {
            return false;
        };
        !check || check_xref_streams(&objects, &streams, &mut budget, &control).is_ok()
    };
    let search = |check: bool| smallest_passing(|limit| passes(limit, check));
    search(true) - search(false)
}

#[test]
fn the_index_array_of_a_cross_reference_stream_is_charged_eight_bytes_a_number() {
    let entries = 40usize;
    let split: Vec<(u64, u64)> = (1..=entries as u64).map(|number| (number, 1)).collect();
    let one = [(1u64, entries as u64)];
    let many = check_cost(&pairs_file(&split, entries));
    let single = check_cost(&pairs_file(&one, entries));
    assert_eq!(many - single, (2 * entries as u64 - 2) * 8);
}

fn long_xref_file(entries: usize) -> Vec<u8> {
    let stream = object_stream(OBJECT_STREAM, &tree_members(), false);
    let xref = framed_object_stream(
        XREF_STREAM,
        &format!("/Type /XRef /Size {entries} /W [1 0 0] /Index [0 {entries}] /Root 1 0 R"),
        &vec![1u8; entries],
        true,
    );
    assemble_with_xref("Hello", &stream, &xref)
}

#[test]
fn a_long_run_of_cross_reference_entries_stops_when_the_deadline_passes_inside_the_loop() {
    let data = long_xref_file(8_000_000);
    let live = WorkControl::default();
    let limits = ProcessingLimits::default().pdf;
    let mut budget = PdfBudget::new(limits, &live);
    let objects = scan_objects(&data, &mut budget, &live).expect("scans");
    let streams =
        decode_object_streams(&objects, data.len() as u64, &mut budget, &live).expect("decodes");
    let run = |control: &WorkControl| {
        let mut budget = PdfBudget::new(limits, control);
        let started = Instant::now();
        let result = check_xref_streams(&objects, &streams, &mut budget, control);
        (result, started.elapsed())
    };
    let (result, whole) = run(&live);
    result.expect("the whole run completes");
    let cut = WorkControl::with_timeout(CancellationToken::new(), whole / 2);
    let (result, _) = run(&cut);
    assert_eq!(
        result
            .expect_err("the deadline passes inside the loop")
            .code(),
        SafetyCode::TimedOut
    );
}
