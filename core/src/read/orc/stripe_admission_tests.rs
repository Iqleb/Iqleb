use self::admission::StripeLimits;
use super::*;
use crate::read::guard::Budget;
use arrow::array::{Int64Array, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use orc_rust::ArrowWriterBuilder;
use std::io::{Seek, SeekFrom, Write};

const STRIPE_CEILING: u64 = 512 * 1024 * 1024;
const FOOTER_HEADROOM: u64 = 64 * 1024;

fn write_orc(path: &Path, rows: usize, stripe_bytes: usize) {
    let schema = Arc::new(Schema::new(vec![
        Field::new("n", DataType::Int64, false),
        Field::new("t", DataType::Utf8, false),
    ]));
    let ids: Vec<i64> = (0..rows as i64)
        .map(|n| n.wrapping_mul(0x9E37_79B9_7F4A_7C15u64 as i64))
        .collect();
    let text: Vec<String> = ids.iter().map(|n| format!("row-{n:x}-{n:o}")).collect();
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int64Array::from(ids)) as _,
            Arc::new(StringArray::from(text)) as _,
        ],
    )
    .unwrap();
    let mut writer = ArrowWriterBuilder::new(File::create(path).unwrap(), schema)
        .with_stripe_byte_size(stripe_bytes)
        .try_build()
        .unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
}

struct Layout {
    footer: proto::Footer,
    footer_start: usize,
    postscript: proto::PostScript,
}

fn layout(data: &[u8]) -> Layout {
    let postscript_start = data.len() - 1 - *data.last().unwrap() as usize;
    let postscript = proto::PostScript::decode(&data[postscript_start..data.len() - 1]).unwrap();
    let footer_start = postscript_start - postscript.footer_length.unwrap() as usize;
    let footer = proto::Footer::decode(&data[footer_start..postscript_start]).unwrap();
    Layout {
        footer,
        footer_start,
        postscript,
    }
}

fn declared_stripe_bytes(path: &Path) -> u64 {
    stripe_sizes(path)[0]
}

fn resize_stripe(path: &Path, extra: u64, insert: bool, grow_stream: bool) {
    let data = std::fs::read(path).unwrap();
    let Layout {
        mut footer,
        footer_start,
        mut postscript,
    } = layout(&data);
    let stripe = &mut footer.stripes[0];
    let stripe_footer_start =
        (stripe.offset() + stripe.index_length() + stripe.data_length()) as usize;
    let stripe_footer_end = stripe_footer_start + stripe.footer_length() as usize;
    let mut stripe_footer =
        proto::StripeFooter::decode(&data[stripe_footer_start..stripe_footer_end]).unwrap();
    if grow_stream {
        let last = stripe_footer.streams.last_mut().unwrap();
        last.length = Some(last.length() + extra);
    }
    let stripe_footer_bytes = stripe_footer.encode_to_vec();
    stripe.data_length = Some(stripe.data_length() + extra);
    stripe.footer_length = Some(stripe_footer_bytes.len() as u64);
    if insert {
        footer.content_length = Some(footer.content_length() + extra);
    }
    let footer_bytes = footer.encode_to_vec();
    postscript.footer_length = Some(footer_bytes.len() as u64);
    let postscript_bytes = postscript.encode_to_vec();
    let mut out = File::create(path).unwrap();
    out.write_all(&data[..stripe_footer_start]).unwrap();
    if insert {
        out.seek(SeekFrom::Current(extra as i64)).unwrap();
    }
    out.write_all(&stripe_footer_bytes).unwrap();
    out.write_all(&data[stripe_footer_end..footer_start])
        .unwrap();
    out.write_all(&footer_bytes).unwrap();
    out.write_all(&postscript_bytes).unwrap();
    out.write_all(&[postscript_bytes.len() as u8]).unwrap();
}

fn pad_last_stream(path: &Path, extra: u64) {
    resize_stripe(path, extra, true, true);
}

fn first_batch_error(path: &Path) -> IqlebError {
    open(path)
        .unwrap()
        .batches
        .next()
        .unwrap()
        .expect_err("the stripe is refused")
}

#[test]
fn a_valid_stripe_above_the_ceiling_is_refused_by_size_not_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.orc");
    write_orc(&path, 1_000, 64 << 20);
    let real = declared_stripe_bytes(&path);
    pad_last_stream(&path, STRIPE_CEILING + 1 - real);
    assert_eq!(declared_stripe_bytes(&path), STRIPE_CEILING + 1);
    let error = first_batch_error(&path);
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let text = error.to_string();
    assert!(text.contains("512 MiB"), "{text}");
    assert!(text.contains("513 MiB"), "{text}");
    assert!(!text.contains("damaged"), "{text}");
}

const MIB: u64 = 1024 * 1024;

fn limits(budget: &Budget, ceiling: u64) -> StripeLimits {
    StripeLimits {
        budget: budget.clone(),
        ceiling,
        chunk: MAX_ORC_CHUNK_BYTES,
        process_memory: budget.limit(),
    }
}

fn limited(path: &Path, budget: &Budget, ceiling: u64) -> BatchSource {
    open_limited(path, limits(budget, ceiling)).unwrap().0
}

fn limited_error(path: &Path, budget: &Budget, ceiling: u64) -> IqlebError {
    match open_limited(path, limits(budget, ceiling)) {
        Err(error) => error,
        Ok((mut source, _)) => source
            .batches
            .next()
            .unwrap()
            .expect_err("the stripe is refused"),
    }
}

fn stripe_sizes(path: &Path) -> Vec<u64> {
    let footer = layout(&std::fs::read(path).unwrap()).footer;
    footer
        .stripes
        .iter()
        .map(|stripe| stripe.index_length() + stripe.data_length())
        .collect()
}

fn drain(source: &mut BatchSource, budget: &Budget) -> (usize, u64) {
    let mut rows = 0;
    let mut most = 0;
    for batch in source.batches.by_ref() {
        rows += batch.unwrap().num_rows();
        most = most.max(budget.used());
    }
    (rows, most)
}

#[test]
fn a_stripe_that_fits_the_budget_converts_and_is_released() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("one.orc");
    write_orc(&path, 400_000, 1 << 30);
    let sizes = stripe_sizes(&path);
    assert_eq!(sizes.len(), 1);
    let budget = Budget::new(&path, 3 * sizes[0] + FOOTER_HEADROOM);
    let mut source = limited(&path, &budget, STRIPE_CEILING);
    let first = source.batches.next().unwrap().unwrap();
    assert_eq!(budget.used(), 3 * sizes[0]);
    let (rows, most) = drain(&mut source, &budget);
    assert_eq!(first.num_rows() + rows, 400_000);
    assert_eq!(most, 3 * sizes[0]);
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_stripe_over_the_budget_is_refused_with_advice() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("one.orc");
    write_orc(&path, 400_000, 1 << 30);
    let held = 3 * stripe_sizes(&path)[0];
    for limit in [held - 1, held / 2] {
        let budget = Budget::new(&path, limit);
        let error = limited_error(&path, &budget, STRIPE_CEILING);
        assert_eq!(error.kind(), "needs-memory", "{error}");
        let text = error.to_string();
        assert!(
            text.contains(&format!("requires {} MiB", held.div_ceil(MIB))),
            "{text}"
        );
        assert!(
            text.contains(&format!("limit is {} MiB", limit / MIB)),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                "IQLEB_MEMORY_BUDGET_MB to {} or more",
                held.div_ceil(MIB)
            )),
            "{text}"
        );
        assert_eq!(budget.used(), 0);
    }
}

#[test]
fn stripes_are_charged_one_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.orc");
    write_orc(&path, 400_000, 1 << 20);
    let sizes = stripe_sizes(&path);
    assert!(sizes.len() >= 4, "{sizes:?}");
    let widest = 3 * sizes.iter().max().unwrap();
    assert!(widest * 2 <= 3 * sizes.iter().sum::<u64>());
    let budget = Budget::new(&path, widest + FOOTER_HEADROOM);
    let mut source = limited(&path, &budget, STRIPE_CEILING);
    let (rows, most) = drain(&mut source, &budget);
    assert_eq!(rows, 400_000);
    assert_eq!(most, widest);
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_stripe_exactly_at_the_ceiling_is_admitted_and_one_byte_over_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("edge.orc");
    write_orc(&path, 1_000, 64 << 20);
    let real = declared_stripe_bytes(&path);
    pad_last_stream(&path, 4 * MIB - real);
    let budget = Budget::new(&path, 1 << 30);
    let mut source = limited(&path, &budget, 4 * MIB);
    let _ = source.batches.next();
    assert_eq!(budget.used(), 12 * MIB);
    drop(source);
    assert_eq!(budget.used(), 0);

    pad_last_stream(&path, 1);
    let error = limited_error(&path, &budget, 4 * MIB);
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let text = error.to_string();
    assert!(
        text.contains("ORC stripe streams requires 5 MiB; limit is 4 MiB"),
        "{text}"
    );
    assert!(!text.contains("IQLEB_MEMORY_BUDGET_MB"), "{text}");
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_damaged_stripe_is_still_refused_as_damaged() {
    let cases = [
        (5 * MIB, true, false),
        (MIB, true, false),
        (5 * MIB, false, true),
        (5 * MIB, false, false),
        (1 << 30, false, false),
    ];
    for (extra, insert, grow_stream) in cases {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lie.orc");
        write_orc(&path, 1_000, 64 << 20);
        resize_stripe(&path, extra, insert, grow_stream);
        let budget = Budget::new(&path, 1 << 30);
        let error = limited_error(&path, &budget, 4 * MIB);
        let case = (extra, insert, grow_stream);
        assert_eq!(error.kind(), "invalid-data", "{case:?}: {error}");
        assert!(error.to_string().contains("probably damaged"), "{error}");
    }
}

#[test]
fn a_stream_longer_than_the_chunk_guard_converts_inside_a_stripe() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.orc");
    write_orc(&path, 1_000, 64 << 20);
    let real = declared_stripe_bytes(&path);
    pad_last_stream(&path, 2 * MIB - real);
    let budget = Budget::new(&path, 1 << 30);
    let mut limits = limits(&budget, 4 * MIB);
    limits.chunk = MIB;
    let (mut source, _) = open_limited(&path, limits).unwrap();
    assert_eq!(drain(&mut source, &budget).0, 1_000);
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_read_inside_the_stripe_streams_may_pass_the_chunk_guard() {
    let file = tempfile::tempfile().unwrap();
    file.set_len(2 * MAX_ORC_CHUNK_BYTES).unwrap();
    let mut reader = GuardedFile::new(file, 2 * MAX_ORC_CHUNK_BYTES, MAX_ORC_CHUNK_BYTES);
    assert!(reader.check_range(0, MAX_ORC_CHUNK_BYTES).is_ok());
    assert!(reader.check_range(0, MAX_ORC_CHUNK_BYTES + 1).is_err());
    reader.streams = 8..MAX_ORC_CHUNK_BYTES + 100;
    assert!(reader.check_range(8, MAX_ORC_CHUNK_BYTES + 92).is_ok());
    assert!(reader.check_range(8, MAX_ORC_CHUNK_BYTES + 93).is_err());
    assert!(reader.check_range(16, MAX_ORC_CHUNK_BYTES + 90).is_err());
    assert!(reader.check_range(0, MAX_ORC_CHUNK_BYTES + 1).is_err());
    assert!(reader
        .check_range(MAX_ORC_CHUNK_BYTES + 100, MAX_ORC_CHUNK_BYTES + 1)
        .is_err());
    assert!(reader.check_range(0, 8).is_ok());
}

#[test]
fn a_stripe_running_past_the_file_is_damaged_not_charged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("past.orc");
    write_orc(&path, 1_000, 64 << 20);
    resize_stripe(&path, 3 * MIB, false, true);
    let budget = Budget::new(&path, MIB);
    let error = limited_error(&path, &budget, 4 * MIB);
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(error.to_string().contains("probably damaged"), "{error}");
    assert_eq!(budget.used(), 0);
}

fn add_index_stream(path: &Path) {
    let data = std::fs::read(path).unwrap();
    let Layout {
        mut footer,
        footer_start,
        mut postscript,
    } = layout(&data);
    let stripe = &mut footer.stripes[0];
    let at = stripe.offset() as usize;
    let stripe_footer_start = at + (stripe.index_length() + stripe.data_length()) as usize;
    let stripe_footer_end = stripe_footer_start + stripe.footer_length() as usize;
    let mut stripe_footer =
        proto::StripeFooter::decode(&data[stripe_footer_start..stripe_footer_end]).unwrap();
    stripe_footer.streams.insert(
        0,
        proto::Stream {
            kind: Some(proto::stream::Kind::RowIndex as i32),
            column: Some(0),
            length: Some(1),
        },
    );
    let stripe_footer_bytes = stripe_footer.encode_to_vec();
    stripe.index_length = Some(1);
    stripe.footer_length = Some(stripe_footer_bytes.len() as u64);
    footer.content_length = Some(footer.content_length() + 1);
    let footer_bytes = footer.encode_to_vec();
    postscript.footer_length = Some(footer_bytes.len() as u64);
    let postscript_bytes = postscript.encode_to_vec();
    let mut out = File::create(path).unwrap();
    out.write_all(&data[..at]).unwrap();
    out.write_all(&[0]).unwrap();
    out.write_all(&data[at..stripe_footer_start]).unwrap();
    out.write_all(&stripe_footer_bytes).unwrap();
    out.write_all(&data[stripe_footer_end..footer_start])
        .unwrap();
    out.write_all(&footer_bytes).unwrap();
    out.write_all(&postscript_bytes).unwrap();
    out.write_all(&[postscript_bytes.len() as u8]).unwrap();
}

#[test]
fn a_stream_longer_than_the_chunk_guard_converts_after_an_index_stream() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("indexed.orc");
    write_orc(&path, 1_000, 64 << 20);
    let real = declared_stripe_bytes(&path);
    pad_last_stream(&path, 2 * MIB - real);
    add_index_stream(&path);
    let budget = Budget::new(&path, 1 << 30);
    let mut limits = limits(&budget, 4 * MIB);
    limits.chunk = MIB;
    let (mut source, _) = open_limited(&path, limits).unwrap();
    assert_eq!(drain(&mut source, &budget).0, 1_000);
    assert_eq!(budget.used(), 0);
}

#[test]
fn the_ceiling_refusal_names_the_ceiling_and_not_the_stripe() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.orc");
    write_orc(&path, 1_000, 64 << 20);
    let real = declared_stripe_bytes(&path);
    pad_last_stream(&path, 9 * MIB - real);
    let budget = Budget::new(&path, 1 << 30);
    let text = limited_error(&path, &budget, 4 * MIB).to_string();
    assert!(
        text.contains("ORC stripe streams requires 9 MiB; limit is 4 MiB"),
        "{text}"
    );
}

#[test]
fn the_advice_scales_with_the_process_memory_the_budget_is_a_share_of() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared.orc");
    write_orc(&path, 400_000, 1 << 30);
    let held = 3 * stripe_sizes(&path)[0];
    let budget = Budget::new(&path, held / 2);
    let mut limits = limits(&budget, STRIPE_CEILING);
    limits.process_memory = 3 * (held / 2);
    let error = match open_limited(&path, limits) {
        Err(error) => error,
        Ok((mut source, _)) => source.batches.next().unwrap().expect_err("refused"),
    };
    let text = error.to_string();
    assert!(
        text.contains(&format!(
            "IQLEB_MEMORY_BUDGET_MB to {} or more",
            (3 * held).div_ceil(MIB)
        )),
        "{text}"
    );
}

#[test]
fn the_advice_divides_by_the_exact_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("exact.orc");
    write_orc(&path, 400_000, 1 << 30);
    let held = 3 * stripe_sizes(&path)[0];
    let types = layout(&std::fs::read(&path).unwrap()).footer.types.len() as u64;
    let exact = types * admission::TYPE_BYTES;
    let budget = Budget::new(&path, exact);
    let mut limits = limits(&budget, STRIPE_CEILING);
    let limits_memory = 1000 * exact + 7;
    limits.process_memory = limits_memory;
    let error = match open_limited(&path, limits) {
        Err(error) => error,
        Ok((mut source, _)) => source.batches.next().unwrap().expect_err("refused"),
    };
    let text = error.to_string();
    assert!(
        text.contains(&format!(
            "IQLEB_MEMORY_BUDGET_MB to {} or more",
            (u128::from(held) * u128::from(limits_memory) / u128::from(exact))
                .div_ceil(u128::from(MIB))
        )),
        "{text}"
    );
}

#[test]
fn the_stripe_footer_read_keeps_the_chunk_guard_of_the_limits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chunk.orc");
    write_orc(&path, 1_000, 64 << 20);
    let budget = Budget::new(&path, 1 << 30);
    let mut limits = limits(&budget, STRIPE_CEILING);
    limits.chunk = 1;
    let error = match open_limited(&path, limits) {
        Err(error) => error,
        Ok((mut source, _)) => source.batches.next().unwrap().expect_err("refused"),
    };
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(error.to_string().contains("probably damaged"), "{error}");
}
