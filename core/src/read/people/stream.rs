use std::io::BufRead;
use std::path::{Path, PathBuf};

use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;

use super::columns::{Cell, Kind, Table};
use super::components::{Component, Components, LeftOut, Shape};
use super::lines::input_failure;
use crate::read::{open_text, BatchSource, TextSource};
use crate::IqlebError;

pub(super) type RowBuilder = fn(&Component) -> Vec<Cell>;

struct Batches<R> {
    components: Components<R>,
    path: PathBuf,
    schema: SchemaRef,
    spec: &'static [(&'static str, Kind)],
    wanted: Option<String>,
    build: RowBuilder,
    done: bool,
}

impl<R: BufRead> Iterator for Batches<R> {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let mut table = Table::new(self.spec);
        while !table.is_full() {
            match self.components.next_component(self.wanted.as_deref()) {
                Ok(Some(component)) => table.push((self.build)(&component)),
                Ok(None) => {
                    self.done = true;
                    break;
                }
                Err(error) => {
                    self.done = true;
                    return Some(Err(error));
                }
            }
        }
        if table.is_empty() {
            return None;
        }
        Some(
            table
                .finish(&self.schema)
                .map_err(|e| IqlebError::read(&self.path, e)),
        )
    }
}

pub(super) fn left_out(
    path: &Path,
    shape: Shape,
    wanted: Option<&str>,
) -> Result<LeftOut, IqlebError> {
    let input = open_text(path, TextSource::Delimited(None))?;
    let mut components = Components::new(input.reader, path, shape);
    while components.next_component(wanted)?.is_some() {}
    Ok(components.left_out)
}

pub(super) fn open(
    path: &Path,
    shape: Shape,
    spec: &'static [(&'static str, Kind)],
    wanted: Option<String>,
    build: RowBuilder,
    note: Option<crate::Note>,
) -> Result<BatchSource, IqlebError> {
    let input = open_text(path, TextSource::Delimited(None))?;
    let components = Components::new(input.reader, path, shape);
    let schema = Table::schema(spec);
    let mut batches = Batches {
        components,
        path: path.to_path_buf(),
        schema: schema.clone(),
        spec,
        wanted,
        build,
        done: false,
    };
    let first = batches.next();
    let batches: Box<dyn Iterator<Item = Result<RecordBatch, IqlebError>> + Send> = match first {
        Some(Err(error)) => return Err(error),
        Some(Ok(batch)) => Box::new(std::iter::once(Ok(batch)).chain(batches)),
        None => Box::new(std::iter::empty()),
    };
    Ok(BatchSource {
        schema,
        total_rows: None,
        bytes_read: None,
        batches,
        note,
        metadata_stats: None,
    })
}

pub(super) fn scan_line_heads(path: &Path, mut each: impl FnMut(&[u8])) -> Result<(), IqlebError> {
    const HEAD: usize = 24;
    let mut reader = open_text(path, TextSource::Delimited(None))?.reader;
    let mut head = Vec::with_capacity(HEAD);
    let mut in_head = true;
    loop {
        let buf = reader.fill_buf().map_err(|e| input_failure(path, e))?;
        if buf.is_empty() {
            each(&head);
            return Ok(());
        }
        let len = buf.len();
        for &byte in buf {
            if byte == b'\n' {
                each(&head);
                head.clear();
                in_head = true;
            } else if in_head {
                head.push(byte);
                in_head = head.len() < HEAD;
            }
        }
        reader.consume(len);
    }
}
