use super::*;
use arrow::array::{Int64Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use calamine::{open_workbook, Data, Reader, Xlsx};

use crate::read::DECIMAL_SCALE_KEY;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const GROUPS: usize = 20;
const BATCHES: usize = 15;
const BATCH_ROWS: usize = 40;

fn schema() -> Arc<Schema> {
    Arc::new(Schema::new(vec![
        Field::new("group", DataType::Int64, false),
        Field::new("text", DataType::Utf8, true),
    ]))
}

fn batch(number: usize) -> RecordBatch {
    let row = |at: usize| number * BATCH_ROWS + at;
    RecordBatch::try_new(
        schema(),
        vec![
            Arc::new(Int64Array::from_iter_values(
                (0..BATCH_ROWS).map(|at| (row(at) % GROUPS) as i64),
            )),
            Arc::new(StringArray::from_iter((0..BATCH_ROWS).map(|at| {
                (row(at) % 11 != 3).then(|| format!("row {}", row(at)))
            }))),
        ],
    )
    .unwrap()
}

fn grouped(rows_per_sheet: u32) -> Split {
    let mut split = Split::by_column(0);
    split.rows_per_sheet = rows_per_sheet;
    split
}

fn write_batches(
    dir: &Path,
    batches: impl Iterator<Item = Result<RecordBatch, IqlebError>> + Send + 'static,
    rows_per_sheet: u32,
    cancellation: &ConversionCancellation,
) -> Result<Outcome, IqlebError> {
    let path = dir.join("out.xlsx");
    write(
        BatchSource {
            schema: schema(),
            total_rows: None,
            bytes_read: None,
            batches: Box::new(batches),
            note: None,
            metadata_stats: None,
        },
        Path::new("in.csv"),
        Destination {
            path: &path,
            display: &path,
        },
        &mut ProgressThrottle::new(|_| {}, None, 0, None),
        cancellation,
        Some(grouped(rows_per_sheet)),
    )
}

fn rows_by_sheet(dir: &Path) -> Vec<Vec<usize>> {
    let mut book: Xlsx<_> = open_workbook(dir.join("out.xlsx")).unwrap();
    book.worksheets()
        .into_iter()
        .map(|(_, range)| {
            let group = range.get_value((1, 0)).cloned();
            range
                .rows()
                .skip(1)
                .map(|cells| {
                    assert_eq!(Some(cells[0].clone()), group);
                    match &cells[1] {
                        Data::String(text) => text.strip_prefix("row ").unwrap().parse().unwrap(),
                        Data::Empty => usize::MAX,
                        other => panic!("unexpected cell {other:?}"),
                    }
                })
                .collect()
        })
        .collect()
}

fn expected(group: usize) -> Vec<usize> {
    (0..BATCHES * BATCH_ROWS)
        .filter(|row| row % GROUPS == group)
        .map(|row| if row % 11 == 3 { usize::MAX } else { row })
        .collect()
}

#[test]
fn interleaved_batches_reach_twenty_sheets_in_source_order() {
    let dir = tempfile::tempdir().unwrap();
    write_batches(
        dir.path(),
        (0..BATCHES).map(|number| Ok(batch(number))),
        1_000,
        &ConversionCancellation::new(),
    )
    .unwrap();
    assert_eq!(
        rows_by_sheet(dir.path()),
        (0..GROUPS).map(expected).collect::<Vec<_>>()
    );
}

#[test]
fn a_full_group_continues_directly_after_its_first_sheet() {
    let dir = tempfile::tempdir().unwrap();
    write_batches(
        dir.path(),
        (0..BATCHES).map(|number| Ok(batch(number))),
        12,
        &ConversionCancellation::new(),
    )
    .unwrap();
    let chunks: Vec<Vec<usize>> = (0..GROUPS)
        .flat_map(|group| {
            expected(group)
                .chunks(12)
                .map(<[usize]>::to_vec)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(chunks.len(), 3 * GROUPS);
    assert_eq!(rows_by_sheet(dir.path()), chunks);
}

#[test]
fn a_stopped_split_leaves_nothing_behind() {
    let cancellation = ConversionCancellation::new();
    let token = cancellation.clone();
    let cancelled = (0..BATCHES).map(move |number| {
        if number == BATCHES - 1 {
            token.cancel();
        }
        Ok(batch(number))
    });
    let failing = (0..BATCHES).map(|number| {
        if number < 5 {
            Ok(batch(number))
        } else {
            Err(IqlebError::ExcelColumnLimit { columns: 1 })
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let whole = (0..BATCHES).map(|number| Ok(batch(number)));
    assert_eq!(
        write_batches(
            &dir.path().join("missing"),
            whole,
            1_000,
            &ConversionCancellation::new()
        )
        .unwrap_err()
        .kind(),
        "write-failed"
    );
    assert!(matches!(
        write_batches(dir.path(), cancelled, 1_000, &cancellation),
        Err(IqlebError::Cancelled { .. })
    ));
    assert!(matches!(
        write_batches(dir.path(), failing, 1_000, &ConversionCancellation::new()),
        Err(IqlebError::ExcelColumnLimit { .. })
    ));
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn one_split_runs_at_a_time() {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let batches = (0..BATCHES).map(|number| {
                    if number == 0 {
                        assert!(!RUNNING.swap(true, Ordering::SeqCst));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    if number == BATCHES - 1 {
                        RUNNING.store(false, Ordering::SeqCst);
                    }
                    Ok(batch(number))
                });
                let dir = tempfile::tempdir().unwrap();
                write_batches(dir.path(), batches, 1_000, &ConversionCancellation::new()).unwrap();
            });
        }
    });
}

#[test]
fn wide_pending_rows_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.xlsx");
    let dest = Destination {
        path: &path,
        display: &path,
    };
    let mut parts = Parts::new(Workbook::new(), dest, 2);
    for group in 0..3 {
        parts.add(group, |_| Ok(())).unwrap();
    }
    let half = 128 * 1024 * 1024;
    let input = Path::new("in.csv");
    parts.hold(0, half - 512, input).unwrap();
    parts.hold(1, half - 512, input).unwrap();
    parts.hold(1, half - 512, input).unwrap();
    parts.hold(2, 256, input).unwrap();
    let error = parts.hold(2, 257, input).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
    assert!(error
        .fields()
        .contains(&("detailTag", "split-pending-rows".to_string())));
}

#[test]
fn a_full_temporary_disk_names_the_space() {
    let code = if cfg!(windows) { 112 } else { 28 };
    let full = io::Error::from_raw_os_error(code);
    let cause = full.to_string();
    let batches = (0..2).map(move |number| {
        if number == 1 {
            std::panic::panic_any(format!("{full:?}"));
        }
        Ok(batch(number))
    });
    let dir = tempfile::tempdir().unwrap();
    let message = write_batches(dir.path(), batches, 1_000, &ConversionCancellation::new())
        .unwrap_err()
        .to_string();
    assert!(message.contains(&cause), "{message}");
    assert!(message.contains("at least 1."), "{message}");
    assert!(message.contains("KiB there"), "{message}");
    assert_eq!(with_space_needed(cause.clone(), 0), cause);
    assert_eq!(with_space_needed("denied".into(), 3 << 30), "denied");
}

#[test]
fn the_space_named_is_never_more_than_the_sheet_holds() {
    let mut decimal = Field::new("decimal", DataType::Utf8, false);
    decimal.set_metadata([(DECIMAL_SCALE_KEY.to_string(), "30".to_string())].into());
    let schema = Arc::new(Schema::new(vec![decimal]));
    let long_one = format!("1.{}", "0".repeat(30));
    let rows = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(StringArray::from(vec![long_one; BATCH_ROWS]))],
    )
    .unwrap();
    assert_eq!(
        space_named_fits(schema, &rows),
        BATCH_ROWS as u64 * "<c r=\"A2\"></c>".len() as u64
    );
    space_named_fits(self::schema(), &batch(0));
}

fn space_named_fits(schema: Arc<Schema>, rows: &RecordBatch) -> u64 {
    let mut cells = Cells::new(schema, std::path::Path::new("in.csv"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.xlsx");
    let dest = Destination {
        path: &path,
        display: &path,
    };
    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    for row in 0..BATCH_ROWS {
        cells
            .write_row(
                worksheet,
                row as u32 + 1,
                (rows, row),
                1,
                Path::new("in"),
                dest,
            )
            .unwrap();
    }
    let package = workbook.save_to_buffer().unwrap();
    let mut package = zip::ZipArchive::new(io::Cursor::new(package)).unwrap();
    let sheet = package.by_name("xl/worksheets/sheet1.xml").unwrap().size();
    let shared = package
        .by_name("xl/sharedStrings.xml")
        .map_or(0, |part| part.size());
    assert!(cells.least_xml_bytes() > 0);
    assert!(cells.least_xml_bytes() <= sheet + shared);
    cells.least_xml_bytes()
}

#[test]
fn a_split_by_time_names_each_group_like_the_text_formats_do() {
    let column = |array: arrow::array::ArrayRef| {
        let batch = RecordBatch::try_from_iter([("at", array)]).unwrap();
        let mut split = Split::by_column(0);
        let mut group_of = split.group_of(&batch).unwrap();
        (0..batch.num_rows()).for_each(|row| {
            group_of(row);
        });
        drop(group_of);
        split.into_values().unwrap()
    };
    assert_eq!(
        column(Arc::new(arrow::array::Date32Array::from(vec![
            19_000, 19_000, -719_162
        ]))),
        ["2022-01-08", "0001-01-01"]
    );
    assert_eq!(
        column(Arc::new(arrow::array::TimestampMicrosecondArray::from(
            vec![0, 1_700_000_000_120_000]
        ))),
        ["1970-01-01T00:00:00", "2023-11-14T22:13:20.120"]
    );
}
