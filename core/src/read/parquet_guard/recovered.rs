use parquet::file::metadata::{ColumnChunkMetaData, FileMetaData, ParquetMetaData};

const UNTOTALLED_WRITER_PREFIX: &str = "parquet-rs version 0.";

pub(crate) fn recovered(metadata: ParquetMetaData) -> parquet::errors::Result<ParquetMetaData> {
    Ok(with_row_total(without_zero_dictionary_offsets(metadata)?))
}

fn without_zero_dictionary_offsets(
    metadata: ParquetMetaData,
) -> parquet::errors::Result<ParquetMetaData> {
    let zeroed = |column: &ColumnChunkMetaData| column.dictionary_page_offset() == Some(0);
    if !metadata
        .row_groups()
        .iter()
        .any(|group| group.columns().iter().any(zeroed))
    {
        return Ok(metadata);
    }
    let groups = metadata
        .row_groups()
        .iter()
        .map(|group| {
            let columns = group
                .columns()
                .iter()
                .map(|column| match zeroed(column) {
                    true => column
                        .clone()
                        .into_builder()
                        .set_dictionary_page_offset(None)
                        .build(),
                    false => Ok(column.clone()),
                })
                .collect::<parquet::errors::Result<Vec<_>>>()?;
            group
                .clone()
                .into_builder()
                .set_column_metadata(columns)
                .build()
        })
        .collect::<parquet::errors::Result<Vec<_>>>()?;
    Ok(ParquetMetaData::new(
        metadata.file_metadata().clone(),
        groups,
    ))
}

fn with_row_total(metadata: ParquetMetaData) -> ParquetMetaData {
    let file = metadata.file_metadata();
    let total = metadata
        .row_groups()
        .iter()
        .fold(0i64, |rows, group| rows.saturating_add(group.num_rows()));
    let untotalled = file.num_rows() == 0
        && total > 0
        && file
            .created_by()
            .is_some_and(|writer| writer.starts_with(UNTOTALLED_WRITER_PREFIX));
    if !untotalled {
        return metadata;
    }
    let file = FileMetaData::new(
        file.version(),
        total,
        file.created_by().map(str::to_string),
        file.key_value_metadata().cloned(),
        file.schema_descr_ptr(),
        file.column_orders().cloned(),
    );
    ParquetMetaData::new(file, metadata.into_builder().take_row_groups())
}
