use std::path::Path;

use ::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

use crate::read::{parquet, parquet_guard};

pub fn walk_accepts_bytes(data: &[u8]) -> bool {
    parquet_guard::walk_accepts_bytes(data)
}

pub fn run_bare_decode(path: &Path) -> Result<(), String> {
    let _recovered = crate::panic_scope::enter();
    std::panic::catch_unwind(|| bare_decode(path))
        .unwrap_or_else(|_| Err("the decoder panicked".to_owned()))
}

fn bare_decode(path: &Path) -> Result<(), String> {
    let open = || std::fs::File::open(path).map_err(|e| e.to_string());
    let mut file = open()?;
    let (admitted, _) = parquet::load_metadata(path, &mut file).map_err(|e| e.to_string())?;
    parquet_guard::check_page_headers(path, &mut file, admitted.metadata())
        .map_err(|e| e.to_string())?;
    let mut reader = ParquetRecordBatchReaderBuilder::new_with_metadata(open()?, admitted)
        .build()
        .map_err(|e| e.to_string())?;
    while let Some(batch) = reader.next().transpose().map_err(|e| e.to_string())? {
        drop(batch);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
