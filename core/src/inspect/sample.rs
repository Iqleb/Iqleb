use crate::cancel::ConversionCancellation;
use crate::format::{CsvOptions, InputFormat, SheetSelector};
use crate::note::Note;
use crate::stats::{marked_cell_string, ColumnStats, StatsAccumulator, StatsGaps};
use crate::types::UiType;
use crate::{read, IqlebError};
use arrow::array::RecordBatch;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

const SAMPLE_ROWS: usize = 10;
pub(crate) const SAMPLE_CELL_MAX_CHARS: usize = 256;

pub(super) struct Sampled {
    pub(super) columns: Vec<(String, UiType, String)>,
    pub(super) row_count: Option<u64>,
    pub(super) sample: Vec<Vec<Option<String>>>,
    pub(super) note: Option<Note>,

    pub(super) scan_stats: Vec<ColumnStats>,

    pub(super) scanned_rows: u64,
    pub(super) scanned_all: bool,

    pub(super) metadata_stats: Option<(Vec<ColumnStats>, Option<StatsGaps>)>,
}

pub(crate) fn cap_sample_cell(cell: Option<String>) -> Option<String> {
    cell.map(
        |text| match text.char_indices().nth(SAMPLE_CELL_MAX_CHARS) {
            Some((end, _)) => format!("{}…", &text[..end]),
            None => text,
        },
    )
}

pub(super) fn next_batch(
    batches: &mut dyn Iterator<Item = Result<RecordBatch, IqlebError>>,
    path: &Path,
) -> Option<Result<RecordBatch, IqlebError>> {
    catch_unwind(AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        batches.next()
    }))
    .unwrap_or_else(|payload| {
        Some(Err(IqlebError::read_detail(
            path,
            crate::Detail::read_refused(crate::convert::reader_panic_message(payload.as_ref())),
        )))
    })
}

pub(super) fn sample_once(
    input: &Path,
    format: InputFormat,
    sheet: Option<&SheetSelector>,
    csv: &CsvOptions,
    force_string: &[String],
) -> Result<Sampled, IqlebError> {
    read::refuse_other_columnar(input, format)?;
    let lists_tables = matches!(
        format,
        InputFormat::Xlsx
            | InputFormat::Xls
            | InputFormat::Xlsb
            | InputFormat::Ods
            | InputFormat::Sqlite
            | InputFormat::Geopackage
            | InputFormat::Icalendar
            | InputFormat::Xpt
            | InputFormat::HtmlTables
    );
    let (source, orders) = match format {
        InputFormat::Parquet => read::parquet::open_ordered(input)?,
        InputFormat::Orc => read::orc::open_ordered(input)?,
        InputFormat::Arrow => read::arrow_ipc::open_ordered(input)?,
        InputFormat::Avro => read::avro::open_ordered(input)?,
        _ => (
            read::open(
                input,
                format,
                sheet.or(lists_tables.then_some(&SheetSelector::All)),
                csv,
                force_string,
                read::SchemaScope::Sample,
                &ConversionCancellation::new(),
            )?,
            Vec::new(),
        ),
    };
    let note = source.note.clone();
    let columns: Vec<(String, UiType, String)> = source
        .schema
        .fields()
        .iter()
        .map(|f| {
            (
                f.name().clone(),
                UiType::from_arrow(f.data_type()).unwrap_or(UiType::String),
                f.data_type().to_string(),
            )
        })
        .collect();

    let mut sample: Vec<Vec<Option<String>>> = Vec::with_capacity(SAMPLE_ROWS);
    let mut counted: u64 = 0;
    let mut observed = 0;
    let mut batches = source.batches;
    let mut ended = false;

    let mut stats = StatsAccumulator::new(&source.schema, &orders);
    while sample.len() < SAMPLE_ROWS || counted < read::BATCH_SIZE as u64 {
        let Some(batch) = next_batch(&mut batches, input) else {
            ended = true;
            break;
        };
        let batch = batch?;
        let mut row = 0;
        while sample.len() < SAMPLE_ROWS && row < batch.num_rows() {
            let cells = (0..batch.num_columns())
                .map(|col| {
                    marked_cell_string(
                        batch.column(col).as_ref(),
                        row,
                        input,
                        columns[col].0.as_str(),
                    )
                    .map(cap_sample_cell)
                })
                .collect::<Result<Vec<_>, _>>()?;
            sample.push(cells);
            row += 1;
        }
        stats.observe(&batch);
        observed += 1;
        counted += batch.num_rows() as u64;
    }

    if !ended && source.total_rows.is_none() && format != InputFormat::Sqlite {
        match next_batch(&mut batches, input) {
            None => ended = true,
            Some(batch) => {
                let batch = batch?;
                stats.observe(&batch);
                observed += 1;
                counted += batch.num_rows() as u64;
                ended = next_batch(&mut batches, input).is_none();
            }
        }
    }
    let row_count = source.total_rows.or(ended.then_some(counted));
    let scanned_rows = stats.rows();

    let scanned_all = ended || source.total_rows == Some(scanned_rows);

    Ok(Sampled {
        columns,
        row_count,
        sample,
        note: note.and_then(|note| note.settled_through(observed)),
        scan_stats: stats.finish(),
        scanned_rows,
        scanned_all,
        metadata_stats: source.metadata_stats.and_then(|f| f()),
    })
}
