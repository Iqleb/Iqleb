use super::super::sharing::{borrowable, SHARED_MEMORY_BYTES, TEXT_BYTES};
use super::*;

fn long_batch(rows: usize, width: impl Fn(usize) -> usize) -> RecordBatch {
    let numbers = Int64Array::from_iter_values(0..rows as i64);
    let texts = StringArray::from_iter_values((0..rows).map(|row| "t".repeat(width(row))));
    batch(vec![("n", Arc::new(numbers)), ("t", Arc::new(texts))])
}

#[test]
fn rows_stay_in_order_for_any_job_count_and_batch_size() {
    let batches = [
        long_batch(9_000, |row| 100 + row % 50),
        long_batch(0, |_| 0),
        long_batch(3, |_| 5),
        long_batch(12_000, |_| 90),
    ];
    assert!(through_a_map(&batches).0.len() > 8 * TEXT_BYTES);
    assert_same(&batches);
    let whole = written(&batches, &ARRAY, 0).0;
    assert!(whole.starts_with(b"\n  {\"n\":0,"));
    assert_eq!(
        whole.windows(2).filter(|pair| pair == b",\n").count(),
        21_002
    );
    assert_eq!(written(&batches, &ARRAY, 3).0, whole);
}

#[test]
fn slices_that_grow_past_the_first_estimate_are_finished_in_order() {
    let batches = [
        long_batch(5_000, |_| 10),
        long_batch(9_000, |row| if row > 4_000 { 900 } else { 1 }),
    ];
    assert_same(&batches);
}

#[test]
fn a_refused_row_in_a_later_slice_keeps_exactly_the_rows_before_it() {
    let rows = 60_000;
    let days = Date32Array::from_iter_values((0..rows).map(|row| {
        if row == 47_123 || row == 47_200 {
            i32::MAX
        } else {
            row
        }
    }));
    let days = batch(vec![("a long column name", Arc::new(days))]);
    let (before, refusal) = through_a_map(std::slice::from_ref(&days));
    assert_eq!(before.iter().filter(|&&byte| byte == b'\n').count(), 47_123);
    assert!(refusal.is_some());
    assert_same(&[days]);
}

struct Full(usize);

impl Write for Full {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.0 == 0 {
            return Err(std::io::Error::other("full"));
        }
        self.0 -= 1;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_write_failure_ends_the_shared_work() {
    let batch = long_batch(20_000, |_| 200);
    for writes in [0, 1, 4] {
        let batches = [Ok(batch.clone()), Ok(batch.clone())].into_iter();
        let target = target("out.jsonl", &LINES);
        let error = write_batches(batches, &mut Full(writes), target, || 3, &mut |_| ());
        assert_eq!(error.unwrap_err().kind(), "write-failed");
    }
}

#[test]
fn only_slots_and_memory_that_nobody_holds_are_borrowed() {
    let memory = 10 * SHARED_MEMORY_BYTES;
    let grant = (2, SHARED_MEMORY_BYTES);
    let limits = (8, memory);
    assert_eq!(borrowable(limits, grant, grant, limits), Some(6));
    assert_eq!(borrowable(limits, (7, grant.1), grant, limits), Some(1));
    assert_eq!(borrowable(limits, (8, grant.1), grant, limits), Some(0));
    assert_eq!(borrowable(limits, grant, grant, (4, memory)), Some(2));
    assert_eq!(borrowable(limits, grant, grant, (2, memory)), Some(0));
    assert_eq!(borrowable(limits, grant, grant, (8, 2 * grant.1)), Some(6));
    assert_eq!(borrowable(limits, grant, grant, (8, 2 * grant.1 - 1)), None);
    assert_eq!(
        borrowable(limits, (2, memory - grant.1), grant, limits),
        Some(6)
    );
    assert_eq!(
        borrowable(limits, (2, memory - grant.1 + 1), grant, limits),
        None
    );
}

#[test]
fn a_grant_of_another_arbiter_borrows_nothing() {
    let memory = 10 * SHARED_MEMORY_BYTES;
    let grant = (2, SHARED_MEMORY_BYTES);
    assert_eq!(borrowable((8, memory), (0, 0), grant, (8, memory)), None);
    assert_eq!(borrowable((8, memory), (2, 0), grant, (8, memory)), None);
    assert_eq!(
        borrowable((8, memory), (1, grant.1), grant, (8, memory)),
        None
    );
}

struct Calls(Vec<Vec<u8>>);

impl Write for Calls {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.push(bytes.to_vec());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_gzip_encoder_gets_separators_and_records_in_separate_writes() {
    let batch = long_batch(2, |_| 1);
    for (layout, expected) in [
        (
            &ARRAY,
            [
                "\n  ",
                "{\"n\":0,\"t\":\"t\"}",
                ",\n  ",
                "{\"n\":1,\"t\":\"t\"}",
            ],
        ),
        (
            &LINES,
            ["{\"n\":0,\"t\":\"t\"}", "\n", "{\"n\":1,\"t\":\"t\"}", "\n"],
        ),
    ] {
        let mut calls = Calls(Vec::new());
        write_pieces(&batch, &mut calls, target("out.json.gz", layout), 0).unwrap();
        assert_eq!(calls.0, expected.map(|text| text.as_bytes().to_vec()));
    }
}

#[test]
fn a_reader_error_comes_after_every_row_read_before_it() {
    let batch = long_batch(9_000, |_| 150);
    let rows = through_a_map(std::slice::from_ref(&batch)).0;
    for jobs in 0..=4 {
        let batches = [Ok(batch.clone()), Ok(batch.clone())].into_iter().chain([
            Err(IqlebError::JsonFieldLimit { columns: 9 }),
            Ok(batch.clone()),
        ]);
        let mut out = Vec::new();
        let target = target("out.jsonl", &LINES);
        let error = write_batches(batches, &mut out, target, || jobs, &mut |_| ());
        assert!(matches!(
            error,
            Err(IqlebError::JsonFieldLimit { columns: 9 })
        ));
        assert!(out == rows.repeat(2), "{jobs} jobs");
    }
}

#[test]
fn the_job_count_may_change_between_batches_and_every_row_is_reported() {
    let batches: Vec<RecordBatch> = (0..12).map(|n| long_batch(3_000 + n, |_| 200)).collect();
    let calls = std::cell::Cell::new(0);
    let jobs = || [0, 3, 1, 4, 0, 2][calls.replace(calls.get() + 1) % 6];
    let (mut out, mut reported) = (Vec::new(), 0);
    let source = batches.iter().cloned().map(Ok);
    let target = target("out.jsonl", &LINES);
    let rows = write_batches(source, &mut out, target, jobs, &mut |rows| reported += rows);
    assert_eq!((rows.unwrap(), reported), (36_066, 36_066));
    assert!(out == through_a_map(&batches).0);
}
