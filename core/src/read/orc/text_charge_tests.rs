use super::length_runs::stream_lengths;
use super::list_elements::MAX_LIST_ELEMENTS_PER_BATCH;
use super::stripe_scaling_tests::{converted_steps, stripe_streams as reader_seed};
use super::text_charge::{
    decoder_refuses, dictionary_lengths, direct_bytes, fit, list_window, Fit, Window,
    MAX_ARRAY_BYTES, TEXT_CHARGE_STEPS,
};
use crate::read::guard::Budget;
use std::io::{Error, Read};
use std::path::Path;

#[allow(dead_code)]
#[path = "../../../tests/orc_stripe_stream_charge/batch_seed.rs"]
mod batch_seed;

struct FailsAfter(Vec<u8>, usize);

impl Read for FailsAfter {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.1 == self.0.len() {
            return Err(Error::other("tail"));
        }
        let count = out.len().min(self.0.len() - self.1);
        out[..count].copy_from_slice(&self.0[self.1..self.1 + count]);
        self.1 += count;
        Ok(count)
    }
}

fn values(stream: impl Read, wide: bool) -> (Option<()>, Vec<u64>) {
    let mut seen = Vec::new();
    let parsed = stream_lengths(stream, wide, |value| {
        seen.push(value);
        true
    });
    (parsed, seen)
}

#[test]
fn a_failed_read_keeps_the_values_before_it() {
    let (parsed, seen) = values(FailsAfter(vec![0, 0, 7], 0), false);
    assert_eq!(parsed, Some(()));
    assert_eq!(seen, [7, 7, 7]);
}

#[test]
fn a_cut_run_is_reported() {
    let (parsed, seen) = values(&[0, 0, 7, 0][..], false);
    assert_eq!(parsed, None);
    assert_eq!(seen, [7, 7, 7]);
}

#[test]
fn orc_reader_run_first_form() {
    let stream = [
        0xff, 0x85, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 2,
    ];
    assert_eq!(values(&stream[..], false), (Some(()), vec![5]));
}

#[test]
fn orc_reader_run_second_form() {
    let past_the_run = [0x8e, 0, 0, 1, 0, 5, 0xc0];
    assert_eq!(values(&past_the_run[..], true), (Some(()), vec![5]));
    let no_advance = [0x8e, 1, 0, 3, 0, 5, 6, 0b01011100];
    assert_eq!(values(&no_advance[..], true), (Some(()), vec![261, 6]));
    let mut full_width = vec![0x80 | (31 << 1), 0, 0, 1, 100];
    full_width.extend_from_slice(&(-1i64).to_be_bytes());
    full_width.push(0xc0);
    assert_eq!(values(&full_width[..], true), (Some(()), vec![99]));
}

#[test]
fn orc_reader_run_third_form() {
    let still = [0xce, 2, 9, 0, 4];
    assert_eq!(values(&still[..], true), (Some(()), vec![9, 9, 5]));
    let mut signed = vec![0xc0 | (31 << 1), 2, 9, 2];
    signed.extend_from_slice(&(-3i64).to_be_bytes());
    assert_eq!(values(&signed[..], true), (Some(()), vec![9, 10, 7]));
}

#[test]
fn the_window_holds_only_its_last_values() {
    let mut window = Window::new(2);
    for value in [5, 1, 1, 1] {
        window.add(value);
    }
    assert_eq!(window.scanned(Some(()), 100), 6);
}

#[test]
fn a_cut_run_assumes_the_worst() {
    let mut window = Window::new(2);
    window.add(5);
    assert_eq!(window.scanned(None, 100), 100);
}

const LIMIT: u64 = 1000;

#[test]
fn a_batch_at_the_limit_fits_and_one_past_it_shrinks() {
    assert_eq!(fit(LIMIT, 8, LIMIT), Fit::Rows(8));
    assert_eq!(fit(LIMIT + 1, 8, LIMIT), Fit::Shrink(4));
}

#[test]
fn a_row_at_the_limit_is_read_and_one_past_it_is_refused() {
    assert_eq!(fit(LIMIT, 1, LIMIT), Fit::Rows(1));
    assert_eq!(fit(LIMIT + 1, 1, LIMIT), Fit::Refused);
}

#[test]
fn a_list_window_is_capped_at_the_element_limit() {
    let cap = MAX_LIST_ELEMENTS_PER_BATCH;
    assert_eq!(list_window(cap), cap);
    assert_eq!(list_window(cap + 1), cap);
}

#[test]
fn the_array_cap_holds_at_the_limit_and_one_past_it() {
    assert_eq!(direct_bytes(MAX_ARRAY_BYTES), MAX_ARRAY_BYTES);
    assert_eq!(direct_bytes(MAX_ARRAY_BYTES + 1), MAX_ARRAY_BYTES);
    assert!(!decoder_refuses(MAX_ARRAY_BYTES));
    assert!(decoder_refuses(MAX_ARRAY_BYTES + 1));
}

#[test]
fn dictionary_entries_are_charged_up_to_the_budget_and_no_further() {
    let budget = Budget::new(Path::new("entries"), 16);
    let four: &[u8] = &[1, 0, 7];
    let read = dictionary_lengths(&budget, 4, || four, false)
        .unwrap()
        .unwrap();
    assert_eq!((read.entries.len(), read.widest), (4, 7));
    drop(read);
    let five: &[u8] = &[2, 0, 7];
    let refused = dictionary_lengths(&budget, 5, || five, false).map(|_| ());
    assert_eq!(refused.unwrap_err().kind(), "needs-memory");
}

fn steps(entries: u64) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("steps.orc");
    let text = batch_seed::Text {
        rows: entries,
        width: entries as usize,
        layout: batch_seed::Layout::ListedEntries { entries, width: 1 },
        broken_tail: None,
    };
    batch_seed::write_file(&path, &text);
    converted_steps(&path, &TEXT_CHARGE_STEPS, Some(entries as usize))
}

#[test]
fn charge_steps_grow_linearly_from_n_to_8n() {
    let (small, large) = (steps(1024), steps(8 * 1024));
    assert!(small > 0);
    assert!(large <= 8 * small + 64, "{small} {large}");
}

fn counted(name: &str, room: u64, size: usize, stream: &[u8]) -> (Option<bool>, usize) {
    let budget = Budget::new(Path::new(name), room * 4);
    TEXT_CHARGE_STEPS.lock().unwrap().insert(name.into(), 0);
    let read = dictionary_lengths(&budget, size, || stream, false);
    let held = read.ok().map(|entries| entries.is_some());
    (held, TEXT_CHARGE_STEPS.lock().unwrap()[Path::new(name)])
}

#[test]
fn the_length_scan_stops_where_the_decoder_does() {
    let wide: &[u8] = &[1, 0, 0x80, 0x80, 0x80, 0x14];
    assert_eq!(counted("array", 1000, 4, wide), (Some(false), 2));
}

#[test]
fn the_length_scan_stops_one_entry_past_the_budget() {
    assert_eq!(counted("room", 4, 10, &[7, 0, 0]), (None, 5));
}
