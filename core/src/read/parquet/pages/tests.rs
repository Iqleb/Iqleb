use super::*;
use parquet::basic::{Compression, Encoding};
use parquet::data_type::ByteArrayType;
use parquet::file::metadata::ParquetMetaDataReader;
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use parquet::schema::types::ColumnPath;

const MIB: usize = 1024 * 1024;

fn bad_tail(value_bytes: usize) -> Vec<u8> {
    let mut value = vec![b'a'; value_bytes];
    value[value_bytes - 2..].copy_from_slice(b"\xe2\x82");
    value
}

fn plain_properties() -> WriterProperties {
    WriterProperties::builder()
        .set_compression(Compression::ZSTD(Default::default()))
        .set_dictionary_enabled(false)
        .set_encoding(Encoding::PLAIN)
        .set_statistics_enabled(EnabledStatistics::None)
        .build()
}

fn written(dir: &Path, rows: &[Vec<u8>]) -> (PathBuf, Arc<File>) {
    let schema = parse_message_type("message m { required binary t (UTF8); }").unwrap();
    let rows: Vec<Vec<ByteArray>> = rows
        .iter()
        .map(|row| vec![ByteArray::from(row.clone())])
        .collect();
    written_with(dir, schema, plain_properties(), &rows, None)
}

fn written_with(
    dir: &Path,
    schema: parquet::schema::types::Type,
    properties: WriterProperties,
    rows: &[Vec<ByteArray>],
    levels: Option<(&[i16], &[i16])>,
) -> (PathBuf, Arc<File>) {
    let path = dir.join("rows.parquet");
    let mut writer = SerializedFileWriter::new(
        File::create(&path).unwrap(),
        Arc::new(schema),
        Arc::new(properties),
    )
    .unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    let mut at = 0;
    for values in rows {
        let (defs, reps) = match levels {
            Some((defs, reps)) => (
                Some(&defs[at..at + values.len()]),
                Some(&reps[at..at + values.len()]),
            ),
            None => (None, None),
        };
        column
            .typed::<ByteArrayType>()
            .write_batch(values, defs, reps)
            .unwrap();
        at += values.len();
    }
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    let file = Arc::new(File::open(&path).unwrap());
    (path, file)
}

fn row_group(file: &Arc<File>) -> RowGroupMetaData {
    ParquetMetaDataReader::new()
        .parse_and_finish(&**file)
        .unwrap()
        .row_group(0)
        .clone()
}

fn page_bytes(file: &Arc<File>, group: &RowGroupMetaData) -> u64 {
    let props = Arc::new(ReaderProperties::builder().build());
    let reader = SerializedRowGroupReader::new(file.clone(), group, None, props).unwrap();
    let mut pages = reader.get_column_page_reader(0).unwrap();
    let mut total = 0;
    while let Some(page) = pages.get_next_page().unwrap() {
        total += page.buffer().len() as u64;
    }
    total
}

fn with_footer_size(group: &RowGroupMetaData, size: i64) -> RowGroupMetaData {
    let column = group
        .column(0)
        .clone()
        .into_builder()
        .set_total_uncompressed_size(size)
        .build()
        .unwrap();
    group
        .clone()
        .into_builder()
        .set_column_metadata(vec![column])
        .build()
        .unwrap()
}

#[test]
fn a_read_that_fits_the_budget_exactly_finds_the_row() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![bad_tail(100), b"x".to_vec()];
    let (path, file) = written(dir.path(), &rows);
    let group = row_group(&file);
    let held = page_bytes(&file, &group);
    let found = first_bad_row(&Budget::new(&path, held), &file, &group, 0);
    assert_eq!(found.unwrap(), Lookup::Row(1));
}

#[test]
fn a_read_one_byte_over_the_budget_is_refused_with_the_memory_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![bad_tail(100), b"x".to_vec()];
    let (path, file) = written(dir.path(), &rows);
    let group = row_group(&file);
    let held = page_bytes(&file, &group);
    let refusal = first_bad_row(&Budget::new(&path, held - 1), &file, &group, 0).unwrap_err();
    assert!(
        matches!(refusal, IqlebError::NeedsMemory { .. }),
        "{refusal}"
    );
    assert!(
        refusal.to_string().contains("the Parquet text lookup"),
        "{refusal}"
    );
    assert!(!refusal.to_string().contains("valid UTF-8"), "{refusal}");
}

#[test]
fn a_page_larger_than_the_budget_is_refused_before_any_value_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![bad_tail(4 * MIB)];
    let (path, file) = written(dir.path(), &rows);
    let refusal =
        first_bad_row(&Budget::new(&path, MIB as u64), &file, &row_group(&file), 0).unwrap_err();
    assert!(
        matches!(refusal, IqlebError::NeedsMemory { .. }),
        "{refusal}"
    );
}

#[test]
fn a_read_ends_at_the_page_boundary_after_sixteen_mib() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows: Vec<Vec<u8>> = (0..40).map(|_| vec![b'a'; MIB]).collect();
    rows[33] = bad_tail(MIB);
    let (path, file) = written(dir.path(), &rows);
    let group = row_group(&file);
    let total = page_bytes(&file, &group);
    assert!(total > 40 * MIB as u64);
    let limit = 17 * MIB as u64;
    let found = first_bad_row(&Budget::new(&path, limit), &file, &group, 0);
    assert_eq!(found.unwrap(), Lookup::Row(34));
}

#[test]
fn the_sizes_in_the_footer_do_not_widen_a_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows: Vec<Vec<u8>> = (0..40).map(|_| vec![b'a'; MIB]).collect();
    rows[33] = bad_tail(MIB);
    let (path, file) = written(dir.path(), &rows);
    let group = row_group(&file);
    for size in [0, -5, 1000, i64::MAX] {
        let lying = with_footer_size(&group, size);
        let found = first_bad_row(&Budget::new(&path, 17 * MIB as u64), &file, &lying, 0);
        assert_eq!(found.unwrap(), Lookup::Row(34), "footer size {size}");
    }
}

#[test]
fn an_empty_row_group_has_no_bad_row() {
    let dir = tempfile::tempdir().unwrap();
    let (path, file) = written(dir.path(), &[]);
    let found = first_bad_row(&Budget::new(&path, MIB as u64), &file, &row_group(&file), 0);
    assert_eq!(found.unwrap(), Lookup::Clean);
}

#[test]
fn a_bad_value_after_many_reads_keeps_its_file_wide_row_number() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows: Vec<Vec<u8>> = (0..40).map(|_| vec![b'a'; MIB]).collect();
    rows[39] = bad_tail(MIB);
    let (path, file) = written(dir.path(), &rows);
    let found = first_bad_row(
        &Budget::new(&path, 17 * MIB as u64),
        &file,
        &row_group(&file),
        0,
    );
    assert_eq!(found.unwrap(), Lookup::Row(40));
}

fn exact_mib_rows(count: usize, bad: usize) -> Vec<Vec<u8>> {
    let mut rows: Vec<Vec<u8>> = (0..count).map(|_| vec![b'a'; MIB - 4]).collect();
    rows[bad] = bad_tail(MIB - 4);
    rows
}

#[test]
fn a_read_holds_pages_up_to_sixteen_mib() {
    let dir = tempfile::tempdir().unwrap();
    let (path, file) = written(dir.path(), &exact_mib_rows(40, 37));
    let group = row_group(&file);
    assert_eq!(page_bytes(&file, &group), 40 * MIB as u64);
    let refusal =
        first_bad_row(&Budget::new(&path, 10 * MIB as u64), &file, &group, 0).unwrap_err();
    assert!(
        matches!(refusal, IqlebError::NeedsMemory { .. }),
        "{refusal}"
    );
}

#[test]
fn a_read_of_exactly_sixteen_mib_of_pages_ends_there() {
    let dir = tempfile::tempdir().unwrap();
    let (path, file) = written(dir.path(), &exact_mib_rows(40, 37));
    let group = row_group(&file);
    let limit = 16 * MIB as u64 + 16 * size_of::<ByteArray>() as u64;
    let found = first_bad_row(&Budget::new(&path, limit), &file, &group, 0);
    assert_eq!(found.unwrap(), Lookup::Row(38));
}

#[test]
fn list_records_are_counted_across_reads_that_end_between_records() {
    let dir = tempfile::tempdir().unwrap();
    let schema = parse_message_type(
        "message m { required group t (LIST) { repeated group list { required binary element (UTF8); } } }",
    )
    .unwrap();
    let rows: Vec<Vec<ByteArray>> = exact_mib_rows(40, 35)
        .into_iter()
        .map(|row| vec![ByteArray::from(row)])
        .collect();
    let defs = vec![1i16; 40];
    let reps = vec![0i16; 40];
    let (path, file) = written_with(
        dir.path(),
        schema,
        plain_properties(),
        &rows,
        Some((&defs, &reps)),
    );
    let found = first_bad_row(
        &Budget::new(&path, 20 * MIB as u64),
        &file,
        &row_group(&file),
        0,
    );
    assert_eq!(found.unwrap(), Lookup::Row(36));
}

#[test]
fn a_dictionary_over_sixteen_mib_does_not_end_the_read_before_the_data() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows: Vec<Vec<u8>> = (0..20u8).map(|at| vec![b'A' + at; MIB]).collect();
    rows[15] = bad_tail(MIB);
    let properties = WriterProperties::builder()
        .set_compression(Compression::ZSTD(Default::default()))
        .set_dictionary_page_size_limit(64 * MIB)
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    let schema = parse_message_type("message m { required binary t (UTF8); }").unwrap();
    let rows: Vec<Vec<ByteArray>> = rows
        .into_iter()
        .map(|row| vec![ByteArray::from(row)])
        .collect();
    let (path, file) = written_with(dir.path(), schema, properties, &rows, None);
    let found = first_bad_row(
        &Budget::new(&path, 40 * MIB as u64),
        &file,
        &row_group(&file),
        0,
    );
    assert_eq!(found.unwrap(), Lookup::Row(16));
}

#[test]
fn a_list_page_is_charged_for_the_levels_it_declares() {
    let dir = tempfile::tempdir().unwrap();
    let schema = parse_message_type(
        "message m { required group t (LIST) { repeated group list { required binary element (UTF8); } } }",
    )
    .unwrap();
    let rows = vec![vec![ByteArray::from(&b"a"[..]); 100]];
    let defs = vec![1i16; 100];
    let reps: Vec<i16> = (0..100).map(|at| i16::from(at > 0)).collect();
    let (path, file) = written_with(
        dir.path(),
        schema,
        plain_properties(),
        &rows,
        Some((&defs, &reps)),
    );
    let group = row_group(&file);
    let held = page_bytes(&file, &group)
        + 100 * 3 * (size_of::<ByteArray>() + 2 * size_of::<i16>()) as u64;
    assert_eq!(
        first_bad_row(&Budget::new(&path, held), &file, &group, 0).unwrap(),
        Lookup::Clean
    );
    let refusal = first_bad_row(&Budget::new(&path, held - 1), &file, &group, 0).unwrap_err();
    assert!(
        matches!(refusal, IqlebError::NeedsMemory { .. }),
        "{refusal}"
    );
}

fn one_record_of_null_elements(dir: &Path, levels: usize) -> (PathBuf, Arc<File>) {
    let schema = parse_message_type(
        "message m { required group t (LIST) { repeated group list { optional binary element (UTF8); } } }",
    )
    .unwrap();
    let path = dir.join("nulls.parquet");
    let mut writer = SerializedFileWriter::new(
        File::create(&path).unwrap(),
        Arc::new(schema),
        Arc::new(plain_properties()),
    )
    .unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    let reps: Vec<i16> = (0..levels).map(|at| i16::from(at > 0)).collect();
    column
        .typed::<ByteArrayType>()
        .write_batch(&[], Some(&vec![1i16; levels]), Some(&reps))
        .unwrap();
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    let file = Arc::new(File::open(&path).unwrap());
    (path, file)
}

#[test]
fn a_list_page_with_as_many_levels_as_the_ceiling_is_charged_not_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let (path, file) = one_record_of_null_elements(dir.path(), LOOKUP_PAGE_LEVELS as usize);
    let refusal =
        first_bad_row(&Budget::new(&path, MIB as u64), &file, &row_group(&file), 0).unwrap_err();
    assert!(
        matches!(refusal, IqlebError::NeedsMemory { .. }),
        "{refusal}"
    );
}

#[test]
fn a_list_page_with_one_level_more_than_the_ceiling_ends_the_lookup_without_a_charge() {
    let dir = tempfile::tempdir().unwrap();
    let (path, file) = one_record_of_null_elements(dir.path(), LOOKUP_PAGE_LEVELS as usize + 1);
    let budget = Budget::new(&path, MIB as u64);
    let found = first_bad_row(&budget, &file, &row_group(&file), 0);
    assert_eq!(found.unwrap(), Lookup::Unread);
    assert_eq!(budget.used(), 0);
}

#[test]
fn the_level_ceiling_is_two_mebi_levels() {
    assert_eq!(LOOKUP_PAGE_LEVELS, 2 * 1024 * 1024);
}

#[test]
fn a_page_above_the_ceiling_ends_the_lookup_instead_of_skipping_to_later_pages() {
    let dir = tempfile::tempdir().unwrap();
    let schema = parse_message_type(
        "message m { required group t (LIST) { repeated group list { optional binary element (UTF8); } } }",
    )
    .unwrap();
    let path = dir.path().join("three_pages.parquet");
    let properties = WriterProperties::builder()
        .set_compression(Compression::ZSTD(Default::default()))
        .set_dictionary_enabled(false)
        .set_encoding(Encoding::PLAIN)
        .set_statistics_enabled(EnabledStatistics::None)
        .set_data_page_row_count_limit(1)
        .build();
    let mut writer = SerializedFileWriter::new(
        File::create(&path).unwrap(),
        Arc::new(schema),
        Arc::new(properties),
    )
    .unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    let levels = LOOKUP_PAGE_LEVELS as usize + 1;
    let huge_reps: Vec<i16> = (0..levels).map(|at| i16::from(at > 0)).collect();
    let typed = column.typed::<ByteArrayType>();
    typed
        .write_batch(&[ByteArray::from(&b"a"[..])], Some(&[2]), Some(&[0]))
        .unwrap();
    typed
        .write_batch(&[], Some(&vec![1i16; levels]), Some(&huge_reps))
        .unwrap();
    typed
        .write_batch(
            &[
                ByteArray::from(&b"\xe2\x82"[..]),
                ByteArray::from(&b"\xac"[..]),
            ],
            Some(&[2, 2]),
            Some(&[0, 1]),
        )
        .unwrap();
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    let file = Arc::new(File::open(&path).unwrap());
    let found = first_bad_row(
        &Budget::new(&path, 64 * MIB as u64),
        &file,
        &row_group(&file),
        0,
    );
    assert_eq!(found.unwrap(), Lookup::Unread);
}

#[test]
fn a_dictionary_page_above_the_level_ceiling_does_not_end_the_lookup() {
    let dir = tempfile::tempdir().unwrap();
    let schema = parse_message_type(
        "message m { required group t (LIST) { repeated group list { required binary element (UTF8); } } }",
    )
    .unwrap();
    let path = dir.path().join("dictionary.parquet");
    let properties = WriterProperties::builder()
        .set_compression(Compression::ZSTD(Default::default()))
        .set_dictionary_page_size_limit(64 * MIB)
        .set_statistics_enabled(EnabledStatistics::None)
        .set_data_page_row_count_limit(1000)
        .build();
    let mut writer = SerializedFileWriter::new(
        File::create(&path).unwrap(),
        Arc::new(schema),
        Arc::new(properties),
    )
    .unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    let entries = LOOKUP_PAGE_LEVELS as usize + 1;
    let mut values: Vec<ByteArray> = (0..entries)
        .map(|at| ByteArray::from(format!("{at:08}").into_bytes()))
        .collect();
    values[entries - 2] = ByteArray::from(&b"\xe2\x82"[..]);
    values[entries - 1] = ByteArray::from(&b"\xac"[..]);
    let typed = column.typed::<ByteArrayType>();
    for chunk in values.chunks(1000) {
        let defs = vec![1i16; chunk.len()];
        let reps = vec![0i16; chunk.len()];
        typed.write_batch(chunk, Some(&defs), Some(&reps)).unwrap();
    }
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    let file = Arc::new(File::open(&path).unwrap());
    let found = first_bad_row(
        &Budget::new(&path, 1024 * 1024 * 1024),
        &file,
        &row_group(&file),
        0,
    );
    assert_eq!(found.unwrap(), Lookup::Row(entries as u64 - 1));
}

fn refusal_after_a_long_list_page(first_element: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let schema = parse_message_type(
        "message m { required group a (LIST) { repeated group list { optional binary element (UTF8); } } required binary b (UTF8); }",
    )
    .unwrap();
    let path = dir.path().join("two_columns.parquet");
    let mut writer = SerializedFileWriter::new(
        File::create(&path).unwrap(),
        Arc::new(schema),
        Arc::new(plain_properties()),
    )
    .unwrap();
    let levels = LOOKUP_PAGE_LEVELS as usize + 1;
    let mut defs = vec![1i16; levels];
    defs[0] = 2;
    let reps: Vec<i16> = (0..levels).map(|at| i16::from(at > 0)).collect();
    let mut group = writer.next_row_group().unwrap();
    let mut long = group.next_column().unwrap().unwrap();
    long.typed::<ByteArrayType>()
        .write_batch(
            &[ByteArray::from(first_element.to_vec())],
            Some(&defs),
            Some(&reps),
        )
        .unwrap();
    long.close().unwrap();
    let mut plain = group.next_column().unwrap().unwrap();
    plain
        .typed::<ByteArrayType>()
        .write_batch(&[ByteArray::from(&b"\xff"[..])], None, None)
        .unwrap();
    plain.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    let metadata =
        ArrowReaderMetadata::load(&File::open(&path).unwrap(), Default::default()).unwrap();
    text_column(&path, &metadata, 0).unwrap().to_string()
}

#[test]
fn a_bad_column_on_a_long_list_page_is_named_before_a_later_bad_column() {
    let refusal = refusal_after_a_long_list_page(b"\xff");
    assert!(
        refusal.contains("column 'a' holds a string that isn't valid UTF-8 (row group 0)"),
        "{refusal}"
    );
}

#[test]
fn a_valid_long_list_page_does_not_hide_a_later_bad_column() {
    let refusal = refusal_after_a_long_list_page(b"x");
    assert!(
        refusal.contains("column 'b' holds a string that isn't valid UTF-8 (row 1)"),
        "{refusal}"
    );
}

#[test]
fn a_long_page_of_map_keys_does_not_hide_the_row_of_a_bad_value() {
    let dir = tempfile::tempdir().unwrap();
    let schema = parse_message_type(
        "message m { required group m (MAP) { repeated group key_value { required binary key (UTF8); optional binary value (UTF8); } } }",
    )
    .unwrap();
    let path = dir.path().join("map.parquet");
    let part = |name: &str| ColumnPath::new(["m", "key_value", name].map(String::from).to_vec());
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_encoding(Encoding::PLAIN)
        .set_statistics_enabled(EnabledStatistics::None)
        .set_column_data_page_size_limit(part("key"), 64 * MIB)
        .set_column_data_page_size_limit(part("value"), 1)
        .build();
    let mut writer = SerializedFileWriter::new(
        File::create(&path).unwrap(),
        Arc::new(schema),
        Arc::new(properties),
    )
    .unwrap();
    let records = 64;
    let entries = LOOKUP_PAGE_LEVELS as usize / records + 1;
    let reps: Vec<i16> = (0..entries).map(|at| i16::from(at > 0)).collect();
    let mut group = writer.next_row_group().unwrap();
    let mut keys = group.next_column().unwrap().unwrap();
    for _ in 0..records {
        keys.typed::<ByteArrayType>()
            .write_batch(
                &vec![ByteArray::from(&b"k"[..]); entries],
                Some(&vec![1i16; entries]),
                Some(&reps),
            )
            .unwrap();
    }
    keys.close().unwrap();
    let mut values = group.next_column().unwrap().unwrap();
    for record in 1..=records {
        let value = if record == 60 { b"\xff" } else { b"x" };
        let mut defs = vec![1i16; entries];
        defs[0] = 2;
        values
            .typed::<ByteArrayType>()
            .write_batch(&[ByteArray::from(value.to_vec())], Some(&defs), Some(&reps))
            .unwrap();
    }
    values.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    let file = Arc::new(File::open(&path).unwrap());
    let budget = Budget::new(&path, MIB as u64);
    let keys = first_bad_row(&budget, &file, &row_group(&file), 0);
    assert_eq!(keys.unwrap(), Lookup::Unread);
    let metadata = ArrowReaderMetadata::load(&*file, Default::default()).unwrap();
    let refusal = text_column(&path, &metadata, 0).unwrap().to_string();
    assert!(
        refusal.contains("column 'm' holds a string that isn't valid UTF-8 (row 60)"),
        "{refusal}"
    );
}
