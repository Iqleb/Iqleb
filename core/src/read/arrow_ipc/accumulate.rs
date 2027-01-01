use arrow::array::{new_empty_array, Array, ArrayData, ArrayRef, RecordBatch};
use arrow::buffer::Buffer;
use arrow::compute::concat;
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use arrow::error::ArrowError;
use arrow::ipc::convert::fb_to_schema;
use arrow::ipc::reader::{read_dictionary, read_record_batch};
use arrow::ipc::{
    root_as_footer, root_as_message, Block, DictionaryBatch, Message, MessageHeader,
    MetadataVersion,
};
use std::collections::HashMap;
use std::fs::File;
use std::mem::size_of;
use std::sync::Arc;

use super::padded::{footer_bytes, read_block};
use crate::read::guard::{charged_repeat, Budget, Charge};
use crate::IqlebError;

const CONTINUATION: [u8; 4] = [0xff; 4];

pub(super) enum OpenError {
    Library(ArrowError),
    Refused(IqlebError),
}

impl From<ArrowError> for OpenError {
    fn from(error: ArrowError) -> Self {
        OpenError::Library(error)
    }
}

impl From<IqlebError> for OpenError {
    fn from(error: IqlebError) -> Self {
        OpenError::Refused(error)
    }
}

pub(super) struct Accumulator {
    version: MetadataVersion,
    values: HashMap<i64, Values>,
    pending: HashMap<i64, Vec<Pending>>,
    pieces: HashMap<i64, Vec<ArrayRef>>,
    users: HashMap<i64, usize>,
    joined: HashMap<i64, Option<ArrayRef>>,
    budget: Budget,
    piece_charges: HashMap<i64, Vec<Charge>>,
    joined_charges: HashMap<i64, Charge>,
    work: u64,
}

struct Values {
    schema: Schema,
    inner: Vec<i64>,
}

struct Pending {
    message: Vec<u8>,
    body: Buffer,
    _charge: Charge,
}

pub(super) type Finished = (HashMap<i64, ArrayRef>, u64, Vec<Charge>);

const DICTIONARY_STAGE: &str = "Arrow IPC dictionaries";

fn child_fields(kind: &DataType) -> Vec<&Field> {
    match kind {
        DataType::Struct(fields) => fields.iter().map(|field| field.as_ref()).collect(),
        DataType::Union(fields, _) => fields.iter().map(|(_, field)| field.as_ref()).collect(),
        DataType::List(field)
        | DataType::LargeList(field)
        | DataType::ListView(field)
        | DataType::LargeListView(field)
        | DataType::FixedSizeList(field, _)
        | DataType::Map(field, _) => vec![field.as_ref()],
        DataType::RunEndEncoded(run_ends, values) => vec![run_ends.as_ref(), values.as_ref()],
        DataType::Dictionary(_, values) => child_fields(values),
        _ => Vec::new(),
    }
}

fn dictionary_id(field: &Field) -> Option<i64> {
    match field.data_type() {
        #[allow(deprecated)]
        DataType::Dictionary(..) => field.dict_id(),
        _ => None,
    }
}

fn value_type(field: &Field) -> Option<&DataType> {
    match field.data_type() {
        DataType::Dictionary(_, values) => Some(values),
        _ => None,
    }
}

fn index_field(field: &Field, values: &mut HashMap<i64, Values>, steps: &mut u64) {
    *steps += 1;
    if let Some(id) = dictionary_id(field) {
        values.entry(id).or_insert_with(|| Values {
            schema: Schema::new(vec![field.clone()]),
            inner: Vec::new(),
        });
    }
    for child in child_fields(field.data_type()) {
        index_field(child, values, steps);
    }
}

fn direct_dictionaries<'a>(kind: &'a DataType, found: &mut Vec<(i64, &'a Field)>) {
    for field in child_fields(kind) {
        match dictionary_id(field) {
            Some(id) => found.push((id, field)),
            None => direct_dictionaries(field.data_type(), found),
        }
    }
}

fn inner_ids(field: &Field, values: &HashMap<i64, Values>) -> Vec<i64> {
    let mut found = Vec::new();
    direct_dictionaries(field.data_type(), &mut found);
    let mut ids: Vec<i64> = found
        .into_iter()
        .filter(|(id, used)| {
            values
                .get(id)
                .is_some_and(|one| value_type(one.schema.field(0)) == value_type(used))
        })
        .map(|(id, _)| id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn dictionaries_in<'a>(
    data: &'a ArrayData,
    kind: &DataType,
    found: &mut Vec<(i64, &'a ArrayData)>,
) {
    for (child, field) in data.child_data().iter().zip(child_fields(kind)) {
        match dictionary_id(field) {
            Some(id) => found.extend(child.child_data().first().map(|values| (id, values))),
            None => dictionaries_in(child, field.data_type(), found),
        }
    }
}

fn decode_values(
    body: &Buffer,
    batch: DictionaryBatch<'_>,
    schema: &Schema,
    known: &HashMap<i64, ArrayRef>,
    version: &MetadataVersion,
) -> Result<ArrayRef, ArrowError> {
    let Some(DataType::Dictionary(_, values)) = schema.fields().first().map(|f| f.data_type())
    else {
        return Err(parse_error("Unable to read the dictionary batch"));
    };
    let data = batch
        .data()
        .ok_or_else(|| parse_error("Unable to read the dictionary batch"))?;
    let schema = Schema::new(vec![Field::new("", values.as_ref().clone(), true)]);
    let decoded = read_record_batch(body, data, Arc::new(schema), known, None, version)?;
    Ok(decoded.column(0).clone())
}

fn dictionary_of(message: &[u8]) -> Result<DictionaryBatch<'_>, ArrowError> {
    root_as_message(message)
        .ok()
        .and_then(|message| message.header_as_dictionary_batch())
        .ok_or_else(|| parse_error("Unable to read the dictionary batch"))
}

fn concat_pieces(pieces: &[ArrayRef]) -> Result<ArrayRef, ArrowError> {
    let refs: Vec<&dyn Array> = pieces.iter().map(|piece| piece.as_ref()).collect();
    concat(&refs).map_err(|e| {
        ArrowError::InvalidArgumentError(format!("Failed to concat delta dictionary: {e}"))
    })
}

impl Accumulator {
    pub(super) fn new(schema: SchemaRef, version: MetadataVersion, budget: Budget) -> Self {
        let mut values = HashMap::new();
        let mut work = 0;
        for field in schema.fields() {
            index_field(field, &mut values, &mut work);
        }
        let inner: Vec<(i64, Vec<i64>)> = values
            .iter()
            .map(|(&id, one)| (id, inner_ids(one.schema.field(0), &values)))
            .collect();
        for (id, ids) in inner {
            if let Some(one) = values.get_mut(&id) {
                one.inner = ids;
            }
        }
        Accumulator {
            version,
            values,
            pending: HashMap::new(),
            pieces: HashMap::new(),
            users: HashMap::new(),
            joined: HashMap::new(),
            budget,
            piece_charges: HashMap::new(),
            joined_charges: HashMap::new(),
            work,
        }
    }

    fn inner(&self, id: i64) -> Vec<i64> {
        self.values
            .get(&id)
            .map_or_else(Vec::new, |values| values.inner.clone())
    }

    fn charge_own(&self, id: i64, array: &ArrayRef) -> Result<Charge, IqlebError> {
        let data = array.to_data();
        let mut shared = Vec::new();
        if let Some(values) = self.values.get(&id) {
            dictionaries_in(&data, values.schema.field(0).data_type(), &mut shared);
        }
        let borrowed: usize = shared
            .iter()
            .map(|(_, values)| values.get_array_memory_size())
            .sum();
        charged_repeat(
            &self.budget,
            DICTIONARY_STAGE,
            1,
            array.get_array_memory_size().saturating_sub(borrowed) as u64,
        )
    }

    fn keep(&mut self, id: i64, piece: ArrayRef) -> Result<(), IqlebError> {
        self.work += piece.len() as u64;
        let charge = self.charge_own(id, &piece)?;
        self.piece_charges.entry(id).or_default().push(charge);
        self.pieces.entry(id).or_default().push(piece);
        Ok(())
    }

    fn decode_pending(&mut self, id: i64, known: &HashMap<i64, ArrayRef>) -> Result<(), OpenError> {
        for pending in self.pending.remove(&id).unwrap_or_default() {
            let batch = dictionary_of(&pending.message)?;
            let Some(values) = self.values.get(&id) else {
                continue;
            };
            #[cfg(test)]
            {
                self.work += values.schema.flattened_fields().len() as u64;
            }
            let piece = decode_values(&pending.body, batch, &values.schema, known, &self.version)?;
            self.keep(id, piece)?;
        }
        Ok(())
    }

    fn join(&mut self, id: i64) -> Result<Option<ArrayRef>, OpenError> {
        if let Some(joined) = self.joined.get(&id) {
            return Ok(joined.clone());
        }
        let mut known = HashMap::new();
        for other in self.inner(id) {
            if let Some(values) = self.join(other)? {
                known.insert(other, values);
            }
        }
        self.decode_pending(id, &known)?;
        let joined = match self.pieces.get(&id).map(Vec::as_slice) {
            None => None,
            Some([only]) => Some(only.clone()),
            Some(many) => {
                let joined = concat_pieces(many)?;
                #[cfg(test)]
                self.count_joined(id, &joined, &known);
                let charge = self.charge_own(id, &joined)?;
                self.joined_charges.insert(id, charge);
                Some(joined)
            }
        };
        self.joined.insert(id, joined.clone());
        Ok(joined)
    }

    #[cfg(test)]
    fn count_joined(&mut self, id: i64, joined: &ArrayRef, known: &HashMap<i64, ArrayRef>) {
        self.work += joined.len() as u64;
        let Some(values) = self.values.get(&id) else {
            return;
        };
        let data = joined.to_data();
        let mut held = Vec::new();
        dictionaries_in(&data, values.schema.field(0).data_type(), &mut held);
        self.work += held
            .iter()
            .filter(|(other, values)| {
                known
                    .get(other)
                    .is_none_or(|one| !one.to_data().ptr_eq(values))
            })
            .map(|(_, values)| values.len() as u64)
            .sum::<u64>();
    }

    fn forget(&mut self, id: i64) -> Result<(), ArrowError> {
        if !self.pieces.contains_key(&id) && !self.pending.contains_key(&id) {
            return Ok(());
        }
        if self.users.get(&id).copied().unwrap_or(0) > 0 {
            return Err(ArrowError::InvalidArgumentError(
                "Cannot replace a dictionary that another dictionary uses".to_string(),
            ));
        }
        if self.pending.remove(&id).is_some() {
            for other in self.inner(id) {
                if let Some(users) = self.users.get_mut(&other) {
                    *users = users.saturating_sub(1);
                }
            }
        }
        self.pieces.remove(&id);
        self.piece_charges.remove(&id);
        Ok(())
    }

    pub(super) fn add(&mut self, body: &Buffer, message: &[u8]) -> Result<(), OpenError> {
        let batch = dictionary_of(message)?;
        let id = batch.id();
        if !batch.isDelta() {
            self.forget(id)?;
        }
        if self
            .values
            .get(&id)
            .is_some_and(|values| !values.inner.is_empty())
        {
            return self.postpone(id, batch.isDelta(), body, message);
        }
        let unknown = Schema::empty();
        let schema = self
            .values
            .get(&id)
            .map_or(&unknown, |values| &values.schema);
        #[cfg(test)]
        {
            self.work += schema.flattened_fields().len() as u64;
        }
        let mut known = HashMap::new();
        let seeded = batch.isDelta().then(|| self.pieces.get(&id)).flatten();
        if let Some(first) = seeded.and_then(|pieces| pieces.first()) {
            known.insert(id, new_empty_array(first.data_type()));
        }
        read_dictionary(body, batch, schema, &mut known, &self.version)?;
        if let Some(piece) = known.remove(&id) {
            self.keep(id, piece)?;
        }
        Ok(())
    }

    fn postpone(
        &mut self,
        id: i64,
        delta: bool,
        body: &Buffer,
        message: &[u8],
    ) -> Result<(), OpenError> {
        if !self.pending.contains_key(&id) {
            if delta {
                return Err(ArrowError::InvalidArgumentError(format!(
                    "No existing dictionary for delta dictionary with id '{id}'"
                ))
                .into());
            }
            for other in self.inner(id) {
                *self.users.entry(other).or_default() += 1;
            }
        }
        let charge = charged_repeat(
            &self.budget,
            DICTIONARY_STAGE,
            1,
            message.len() as u64 + body.len() as u64,
        )?;
        self.pending.entry(id).or_default().push(Pending {
            message: message.to_vec(),
            body: body.clone(),
            _charge: charge,
        });
        Ok(())
    }

    pub(super) fn finish(mut self) -> Result<Finished, OpenError> {
        let ids: Vec<i64> = self.values.keys().copied().collect();
        let mut dictionaries = HashMap::new();
        for id in ids {
            if let Some(joined) = self.join(id)? {
                dictionaries.insert(id, joined);
            }
        }
        let mut held: Vec<Charge> = self.joined_charges.into_values().collect();
        for (id, mut charges) in self.piece_charges {
            if self.pieces.get(&id).is_some_and(|pieces| pieces.len() == 1) {
                held.append(&mut charges);
            }
        }
        Ok((dictionaries, self.work, held))
    }
}

pub(super) struct Accumulated {
    schema: SchemaRef,
    version: MetadataVersion,
    dictionaries: HashMap<i64, ArrayRef>,
    blocks: Vec<Block>,
    _held: Vec<Charge>,
}

fn parse_error(what: &str) -> ArrowError {
    ArrowError::ParseError(what.to_string())
}

fn framed(bytes: &[u8]) -> Result<&[u8], ArrowError> {
    match bytes.get(..4) {
        Some(head) if head == CONTINUATION => bytes.get(8..),
        Some(_) => bytes.get(4..),
        None => None,
    }
    .ok_or_else(|| parse_error("message is too short"))
}

fn message_of(bytes: &[u8], version: MetadataVersion) -> Result<Message<'_>, ArrowError> {
    let message = root_as_message(framed(bytes)?)
        .map_err(|err| ArrowError::ParseError(format!("Unable to get root as message: {err:?}")))?;
    if version != MetadataVersion::V1 && message.version() != version {
        return Err(ArrowError::IpcError(
            "Could not read IPC message as metadata versions mismatch".to_string(),
        ));
    }
    Ok(message)
}

impl Accumulated {
    pub(super) fn open(file: &File, budget: &Budget) -> Result<Option<Self>, OpenError> {
        Self::open_counted(file, budget).map(|opened| opened.map(|(accumulated, _)| accumulated))
    }

    pub(super) fn open_counted(
        file: &File,
        budget: &Budget,
    ) -> Result<Option<(Self, u64)>, OpenError> {
        let bytes = footer_bytes(file).ok_or_else(|| parse_error("Unable to read the footer"))?;
        let footer = root_as_footer(&bytes).map_err(|err| {
            ArrowError::ParseError(format!("Unable to get root as footer: {err:?}"))
        })?;
        let listed = footer.dictionaries().filter(|blocks| !blocks.is_empty());
        let Some(listed) = listed else {
            return Ok(None);
        };
        let blocks = footer
            .recordBatches()
            .ok_or_else(|| parse_error("Unable to get record batches from IPC Footer"))?;
        let ipc_schema = footer
            .schema()
            .ok_or_else(|| parse_error("Unable to get the schema from IPC Footer"))?;
        if !ipc_schema.endianness().equals_to_target_endianness() {
            return Err(ArrowError::IpcError(
                "the endianness of the source system does not match the endianness of the target system.".to_owned(),
            )
            .into());
        }
        let schema: SchemaRef = Arc::new(fb_to_schema(ipc_schema));
        let version = footer.version();
        let mut accumulator = Accumulator::new(schema.clone(), version, budget.clone());
        for block in listed {
            let buffer =
                read_block(file, block).ok_or_else(|| parse_error("Unable to read a block"))?;
            let message = message_of(&buffer, version)?;
            match message.header_type() {
                MessageHeader::DictionaryBatch => accumulator.add(
                    &buffer.slice(block.metaDataLength() as usize),
                    framed(&buffer)?,
                )?,
                other => {
                    return Err(ArrowError::ParseError(format!(
                        "Expecting DictionaryBatch in dictionary blocks, found {other:?}."
                    ))
                    .into())
                }
            }
        }
        let (dictionaries, work, mut held) = accumulator.finish()?;
        held.push(charged_repeat(
            budget,
            "Arrow IPC block list",
            size_of::<Block>() as u64,
            blocks.len() as u64,
        )?);
        Ok(Some((
            Accumulated {
                schema,
                version,
                dictionaries,
                blocks: blocks.iter().copied().collect(),
                _held: held,
            },
            work,
        )))
    }

    pub(super) fn schema(&self) -> SchemaRef {
        self.schema.clone()
    }

    pub(super) fn next(
        &self,
        file: &File,
        index: usize,
    ) -> Option<Result<RecordBatch, ArrowError>> {
        let block = self.blocks.get(index)?;
        self.batch(file, block).transpose()
    }

    fn batch(&self, file: &File, block: &Block) -> Result<Option<RecordBatch>, ArrowError> {
        let buffer =
            read_block(file, block).ok_or_else(|| parse_error("Unable to read a block"))?;
        let message = message_of(&buffer, self.version)?;
        match message.header_type() {
            MessageHeader::Schema => Err(ArrowError::IpcError(
                "Not expecting a schema when messages are read".to_string(),
            )),
            MessageHeader::RecordBatch => {
                let batch = message.header_as_record_batch().ok_or_else(|| {
                    ArrowError::IpcError("Unable to read IPC message as record batch".to_string())
                })?;
                read_record_batch(
                    &buffer.slice(block.metaDataLength() as usize),
                    batch,
                    self.schema.clone(),
                    &self.dictionaries,
                    None,
                    &message.version(),
                )
                .map(Some)
            }
            MessageHeader::NONE => Ok(None),
            other => Err(ArrowError::InvalidArgumentError(format!(
                "Reading types other than record batches not yet supported, unable to read {other:?}"
            ))),
        }
    }
}
