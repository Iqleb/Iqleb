use arrow::array::{new_null_array, Array, ArrayRef, AsArray, RecordBatch};
use arrow::buffer::{Buffer, NullBuffer};
use arrow::datatypes::SchemaRef;
use arrow::error::ArrowError;
use arrow::ipc::convert::fb_to_schema;
use arrow::ipc::reader::read_record_batch;
use arrow::ipc::{root_as_footer, root_as_message, Block, MetadataVersion};
use std::collections::HashMap;
use std::fs::File;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use super::accumulate::{Accumulator, OpenError};
use super::footer::read_at;
use super::message::{count_slots, flatbuffer};
use crate::read::guard::{Budget, Charge};
use crate::read::text_leaves::text_leaves;
use crate::{Detail, IqlebError, Ours, TextUnit};

pub(super) fn read_block(file: &File, block: &Block) -> Option<Buffer> {
    let offset = u64::try_from(block.offset()).ok()?;
    let len =
        usize::try_from(block.metaDataLength()).ok()? + usize::try_from(block.bodyLength()).ok()?;
    read_at(file, offset, len).ok().map(Buffer::from_vec)
}

fn uses_padding(array: &dyn Array, parent: Option<&NullBuffer>) -> bool {
    if let Some(dictionary) = array.as_any_dictionary_opt() {
        let (keys, values) = (dictionary.keys(), dictionary.values());
        return values.len() == 1
            && values.null_count() == 1
            && NullBuffer::union(keys.nulls(), parent)
                .map_or(!keys.is_empty(), |nulls| nulls.null_count() < nulls.len());
    }
    if let Some(array) = array.as_struct_opt() {
        let nulls = NullBuffer::union(parent, array.nulls());
        return array
            .columns()
            .iter()
            .any(|column| uses_padding(column.as_ref(), nulls.as_ref()));
    }
    if let Some(array) = array.as_list_opt::<i32>() {
        return uses_padding(array.values().as_ref(), None);
    }
    if let Some(array) = array.as_list_opt::<i64>() {
        return uses_padding(array.values().as_ref(), None);
    }
    if let Some(array) = array.as_fixed_size_list_opt() {
        return uses_padding(array.values().as_ref(), None);
    }
    array
        .as_map_opt()
        .is_some_and(|array| uses_padding(array.entries(), None))
}

pub(super) fn footer_bytes(file: &File) -> Option<Vec<u8>> {
    let file_len = file.metadata().ok()?.len();
    let tail = read_at(file, file_len.checked_sub(10)?, 10).ok()?;
    let footer_len = u64::from(u32::from_le_bytes(tail[..4].try_into().ok()?));
    read_at(
        file,
        file_len.checked_sub(10 + footer_len)?,
        footer_len as usize,
    )
    .ok()
}

pub(super) fn footer_schema(file: &File) -> Option<SchemaRef> {
    let footer_bytes = footer_bytes(file)?;
    Some(Arc::new(fb_to_schema(
        root_as_footer(&footer_bytes).ok()?.schema()?,
    )))
}

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn text_column_steps(path: &Path, batch: Option<usize>) -> u64 {
    STEPS.with(|steps| steps.set(0));
    let _ = text_column(path, batch);
    STEPS.with(|steps| steps.get())
}

pub(super) fn text_column(path: &Path, batch: Option<usize>) -> Option<IqlebError> {
    let file = File::open(path).ok()?;
    let schema = footer_schema(&file)?;
    let (leaves, _) = text_leaves(&schema, None);
    let budget = Budget::for_conversion(path);
    let mut refused = None;
    let mut hit = |keep: Range<usize>| {
        refused = None;
        let (_, masked) = text_leaves(&schema, Some(keep));
        #[cfg(test)]
        STEPS.with(|steps| steps.set(steps.get() + masked.fields().len() as u64));
        match PaddedDictionaries::open(&file, Arc::new(masked), String::new(), &budget) {
            Err(refusal) => {
                refused = Some(refusal);
                true
            }
            Ok(None) => true,
            Ok(Some(blocks)) => batch.is_some_and(|index| {
                blocks
                    .batch(&file, index)
                    .is_err_and(|error| is_text_error(&error))
            }),
        }
    };
    let upto = |at: usize| 0..leaves[at].0 + 1;
    let alone = |at: usize| leaves[at].0..leaves[at].0 + 1;
    let (mut low, mut high) = (0, leaves.len().checked_sub(1)?);
    if !hit(upto(high)) {
        return None;
    }
    while low < high {
        let middle = (low + high) / 2;
        if hit(upto(middle)) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    let found = if hit(alone(low)) {
        Some(low)
    } else {
        (0..leaves.len()).find(|at| hit(alone(*at)))
    };
    if refused.is_some() {
        return refused;
    }
    let (_, _, column) = leaves.into_iter().nth(found?)?;
    Some(IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::ColumnTextNotUtf8 {
            column,
            place: batch.map(|index| (TextUnit::RecordBatch, index as u64)),
        }),
    })
}

pub(super) fn is_text_error(error: &ArrowError) -> bool {
    matches!(error, ArrowError::InvalidArgumentError(message) if message.contains("Invalid UTF8") || message.contains("non-UTF-8 data"))
}

pub(super) struct PaddedDictionaries {
    schema: SchemaRef,
    version: MetadataVersion,
    dictionaries: HashMap<i64, ArrayRef>,
    pub(super) blocks: Vec<Block>,
    refusal: String,
    strict: Option<SchemaRef>,
    slots: Vec<bool>,
    _held: Vec<Charge>,
}

impl PaddedDictionaries {
    pub(super) fn open(
        file: &File,
        schema: SchemaRef,
        refusal: String,
        budget: &Budget,
    ) -> Result<Option<Self>, IqlebError> {
        let Some(footer_bytes) = footer_bytes(file) else {
            return Ok(None);
        };
        let Ok(footer) = root_as_footer(&footer_bytes) else {
            return Ok(None);
        };
        let mut accumulator = Accumulator::new(schema.clone(), footer.version(), budget.clone());
        for block in footer.dictionaries().into_iter().flatten() {
            let Some(buffer) = read_block(file, block) else {
                return Ok(None);
            };
            let Some(bytes) = flatbuffer(&buffer, block.metaDataLength() as usize, &[]) else {
                return Ok(None);
            };
            match accumulator.add(&buffer.slice(block.metaDataLength() as usize), &bytes) {
                Ok(()) => {}
                Err(OpenError::Refused(refused)) => return Err(refused),
                Err(OpenError::Library(_)) => return Ok(None),
            }
        }
        let (mut dictionaries, _, held) = match accumulator.finish() {
            Ok(finished) => finished,
            Err(OpenError::Refused(refused)) => return Err(refused),
            Err(OpenError::Library(_)) => return Ok(None),
        };
        for dictionary in dictionaries.values_mut().filter(|d| d.is_empty()) {
            *dictionary = new_null_array(dictionary.data_type(), 1);
        }
        let Some(listed) = footer.recordBatches() else {
            return Ok(None);
        };
        Ok(Some(Self {
            schema,
            version: footer.version(),
            dictionaries,
            blocks: listed.iter().copied().collect(),
            refusal,
            strict: None,
            slots: count_slots(footer.schema()),
            _held: held,
        }))
    }

    pub(super) fn restoring(mut self, strict: SchemaRef) -> Self {
        self.strict = Some(strict);
        self
    }

    fn refusal(&self) -> ArrowError {
        ArrowError::InvalidArgumentError(self.refusal.clone())
    }

    pub(super) fn batch(&self, file: &File, index: usize) -> Result<RecordBatch, ArrowError> {
        let block = self.blocks.get(index).ok_or_else(|| self.refusal())?;
        let buffer = read_block(file, block).ok_or_else(|| self.refusal())?;
        let bytes = flatbuffer(&buffer, block.metaDataLength() as usize, &self.slots)
            .ok_or_else(|| self.refusal())?;
        let message = root_as_message(&bytes).map_err(|_| self.refusal())?;
        let batch = read_record_batch(
            &buffer.slice(block.metaDataLength() as usize),
            message
                .header_as_record_batch()
                .ok_or_else(|| self.refusal())?,
            self.schema.clone(),
            &self.dictionaries,
            None,
            &self.version,
        )?;
        if batch
            .columns()
            .iter()
            .any(|column| uses_padding(column.as_ref(), None))
        {
            return Err(self.refusal());
        }
        match &self.strict {
            Some(strict) => super::masked::restore(&batch, strict),
            None => Ok(batch),
        }
    }
}
