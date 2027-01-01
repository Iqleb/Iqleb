use arrow::array::RecordBatch;
use arrow::ipc::writer::{FileWriter, IpcWriteOptions};

pub fn ipc_bytes(batch: &RecordBatch, options: IpcWriteOptions) -> Vec<u8> {
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new_with_options(&mut out, &batch.schema(), options).unwrap();
    writer.write(batch).unwrap();
    writer.finish().unwrap();
    drop(writer);
    out
}

pub fn ipc_file(batch: &RecordBatch) -> Vec<u8> {
    ipc_bytes(batch, IpcWriteOptions::default())
}
