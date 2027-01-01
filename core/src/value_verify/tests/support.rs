use super::*;

pub(super) fn schema() -> Arc<Schema> {
    Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, true),
        Field::new("name", DataType::Utf8, true),
        Field::new("score", DataType::Float64, true),
    ]))
}

pub(super) fn base(rows: usize) -> RecordBatch {
    let ids = Int64Array::from_iter((0..rows as i64).map(Some));
    let names = StringArray::from_iter((0..rows).map(|i| (i % 5 != 2).then(|| format!("n{i}"))));
    let scores = Float64Array::from_iter((0..rows).map(|i| Some(i as f64 / 4.0)));
    RecordBatch::try_new(
        schema(),
        vec![Arc::new(ids), Arc::new(names), Arc::new(scores)],
    )
    .unwrap()
}

pub(super) fn write(path: &Path, to: OutputFormat, batch: &RecordBatch) {
    let file = File::create(path).unwrap();
    if to == OutputFormat::Parquet {
        let mut writer = ArrowWriter::try_new(file, batch.schema(), None).unwrap();
        writer.write(batch).unwrap();
        writer.close().unwrap();
    } else {
        let mut writer = arrow::ipc::writer::FileWriter::try_new(file, &batch.schema()).unwrap();
        writer.write(batch).unwrap();
        writer.finish().unwrap();
    }
}

pub(super) fn read(path: &Path, to: OutputFormat) -> RecordBatch {
    let file = File::open(path).unwrap();
    let batches: Vec<RecordBatch> = if to == OutputFormat::Parquet {
        ParquetRecordBatchReaderBuilder::try_new(file)
            .unwrap()
            .build()
            .unwrap()
            .map(Result::unwrap)
            .collect()
    } else {
        arrow::ipc::reader::FileReader::try_new(file, None)
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    arrow::compute::concat_batches(&batches[0].schema(), &batches).unwrap()
}

pub(super) fn with_column(
    batch: &RecordBatch,
    index: usize,
    column: ArrayRef,
    nullable: bool,
) -> RecordBatch {
    let mut fields: Vec<Field> = batch
        .schema()
        .fields()
        .iter()
        .map(|f| (**f).clone())
        .collect();
    fields[index] = Field::new(fields[index].name(), column.data_type().clone(), nullable);
    let mut columns = batch.columns().to_vec();
    columns[index] = column;
    RecordBatch::try_new(Arc::new(Schema::new(fields)), columns).unwrap()
}

pub(super) fn run(
    to: OutputFormat,
    rows: usize,
    corrupt: impl Fn(RecordBatch) -> RecordBatch + 'static,
) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    write(&input, OutputFormat::Parquet, &base(rows));
    let output = dir.path().join(format!("out.{}", to.extension()));
    std::fs::write(&output, b"previous contents").unwrap();
    BEFORE_COMPARE.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move |staged| {
            write(staged, to, &corrupt(read(staged, to)));
        }));
    });
    let options = ConvertOptions {
        to,
        verify_values: true,
        ..Default::default()
    };
    let result = convert(&input, &output, &options, |_| {});
    BEFORE_COMPARE.with(|hook| *hook.borrow_mut() = None);
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    match result {
        Ok(_) => Ok(()),
        Err(error) => {
            assert!(
                matches!(&error, IqlebError::VerifyImageMismatch { level, .. } if level == "values"),
                "{error}"
            );
            assert_eq!(std::fs::read(&output).unwrap(), b"previous contents");
            assert_eq!(
                names,
                ["in.parquet".to_string(), format!("out.{}", to.extension())]
            );
            Err(error.to_string())
        }
    }
}

pub(super) const TARGETS: [OutputFormat; 2] = [OutputFormat::Parquet, OutputFormat::Arrow];

pub(super) fn next_id_at(row: usize) -> impl Fn(RecordBatch) -> RecordBatch {
    move |batch| {
        let ids = batch.column(0).as_any().downcast_ref::<Int64Array>();
        let mut ids: Vec<i64> = ids.unwrap().iter().map(Option::unwrap).collect();
        ids[row] += 1;
        with_column(&batch, 0, Arc::new(Int64Array::from(ids)), true)
    }
}

pub(super) fn digest_of(column: ArrayRef, nullable: bool) -> super::ValueDigest {
    let schema = Arc::new(Schema::new(vec![Field::new(
        "c",
        column.data_type().clone(),
        nullable,
    )]));
    let mut digest = super::ValueDigest::new(&schema, Path::new("o")).unwrap();
    digest.push(&RecordBatch::try_new(schema, vec![column]).unwrap());
    digest.finish();
    digest
}

pub(super) fn differs(left: ArrayRef, right: ArrayRef) -> bool {
    super::first_difference(&digest_of(left, true), &digest_of(right, true)).is_some()
}
