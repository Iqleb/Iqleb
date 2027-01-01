use arrow::datatypes::Schema;
use arrow::ipc::convert::{metadata_to_fb, IpcSchemaEncoder};
use arrow::ipc::writer::DictionaryTracker;
use arrow::ipc::{
    Block, BodyCompression, BodyCompressionArgs, BodyCompressionMethod, Buffer, CompressionType,
    DictionaryBatch, DictionaryBatchArgs, FieldNode, Footer, FooterArgs, Message, MessageArgs,
    MessageHeader, MetadataVersion, RecordBatch, RecordBatchArgs,
};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Counts {
    Aligned,
    Polars,
}

pub(super) const LEGACY_KEY: &str = "ARROW:experimental_compression";

pub(super) struct Part {
    pub views: usize,
    pub dictionary: Option<i64>,
    pub delta: bool,
    pub rows: i64,
    pub nodes: Vec<(i64, i64)>,
    pub buffers: Vec<Vec<u8>>,
    pub compression: Option<CompressionType>,
    pub metadata: HashMap<String, String>,
}

pub(super) struct Layout {
    pub version: MetadataVersion,
    pub schema: Schema,
    pub schema_message_metadata: HashMap<String, String>,
    pub parts: Vec<Part>,
    pub counts: Counts,
}

enum Kind<'a> {
    Schema,
    Part(&'a Part),
}

pub(super) fn int64_part(values: &[i64], metadata: HashMap<String, String>) -> Part {
    Part {
        views: 0,
        dictionary: None,
        delta: false,
        rows: values.len() as i64,
        nodes: vec![(values.len() as i64, 0)],
        buffers: vec![
            Vec::new(),
            values.iter().flat_map(|v| v.to_le_bytes()).collect(),
        ],
        compression: None,
        metadata,
    }
}

pub(super) fn stored_uncompressed(buffer: &[u8]) -> Vec<u8> {
    let mut out = (-1i64).to_le_bytes().to_vec();
    out.extend_from_slice(buffer);
    out
}

fn padded(len: usize) -> usize {
    len.next_multiple_of(8)
}

fn body_of(part: &Part) -> (Vec<u8>, Vec<(i64, i64)>) {
    let mut body = Vec::new();
    let mut spans = Vec::new();
    for buffer in &part.buffers {
        spans.push((body.len() as i64, buffer.len() as i64));
        body.extend_from_slice(buffer);
        body.resize(padded(body.len()), 0);
    }
    (body, spans)
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

fn field(bytes: &[u8], table: usize, index: usize) -> usize {
    let vtable = table - i32::from_le_bytes(bytes[table..table + 4].try_into().unwrap()) as usize;
    let at = vtable + 4 + 2 * index;
    table + u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()) as usize
}

fn polars_counts(flatbuffer: &[u8]) -> Vec<u8> {
    let message = u32_at(flatbuffer, 0);
    let header = field(flatbuffer, message, 2);
    let header = header + u32_at(flatbuffer, header);
    let batch = match flatbuffer[field(flatbuffer, message, 1)] {
        3 => header,
        _ => {
            let data = field(flatbuffer, header, 1);
            data + u32_at(flatbuffer, data)
        }
    };
    let slot = field(flatbuffer, batch, 4);
    let vector = slot + u32_at(flatbuffer, slot);
    let count = u32_at(flatbuffer, vector);
    let mut out = flatbuffer.to_vec();
    out.resize(out.len().next_multiple_of(8), 0);
    let moved = out.len();
    out.extend_from_slice(&flatbuffer[vector..vector + 4 + 8 * count]);
    out[slot..slot + 4].copy_from_slice(&((moved - slot) as u32).to_le_bytes());
    out
}

fn framed(flatbuffer: &[u8]) -> Vec<u8> {
    let length = padded(flatbuffer.len());
    let mut out = vec![0xff; 4];
    out.extend_from_slice(&(length as i32).to_le_bytes());
    out.extend_from_slice(flatbuffer);
    out.resize(8 + length, 0);
    out
}

fn message_bytes(layout: &Layout, kind: &Kind<'_>, spans: &[(i64, i64)], body_len: i64) -> Vec<u8> {
    let mut fbb = IpcSchemaEncoder::new().schema_to_fb(&Schema::empty());
    fbb.reset();
    let (header_type, header, metadata) = match kind {
        Kind::Schema => {
            let mut tracker = DictionaryTracker::new(true);
            let header = IpcSchemaEncoder::new()
                .with_dictionary_tracker(&mut tracker)
                .schema_to_fb_offset(&mut fbb, &layout.schema);
            (
                MessageHeader::Schema,
                header.as_union_value(),
                &layout.schema_message_metadata,
            )
        }
        Kind::Part(part) => {
            let nodes: Vec<FieldNode> = part
                .nodes
                .iter()
                .map(|&(len, nulls)| FieldNode::new(len, nulls))
                .collect();
            let buffers: Vec<Buffer> = spans
                .iter()
                .map(|&(offset, len)| Buffer::new(offset, len))
                .collect();
            let nodes = fbb.create_vector(&nodes);
            let buffers = fbb.create_vector(&buffers);
            let compression = part.compression.map(|codec| {
                BodyCompression::create(
                    &mut fbb,
                    &BodyCompressionArgs {
                        codec,
                        method: BodyCompressionMethod::BUFFER,
                    },
                )
            });
            let counts = (part.views > 0).then(|| fbb.create_vector(&vec![0i64; part.views]));
            let batch = RecordBatch::create(
                &mut fbb,
                &RecordBatchArgs {
                    length: part.rows,
                    nodes: Some(nodes),
                    buffers: Some(buffers),
                    compression,
                    variadicBufferCounts: counts,
                },
            );
            match part.dictionary {
                None => (
                    MessageHeader::RecordBatch,
                    batch.as_union_value(),
                    &part.metadata,
                ),
                Some(id) => {
                    let dictionary = DictionaryBatch::create(
                        &mut fbb,
                        &DictionaryBatchArgs {
                            id,
                            data: Some(batch),
                            isDelta: part.delta,
                        },
                    );
                    (
                        MessageHeader::DictionaryBatch,
                        dictionary.as_union_value(),
                        &part.metadata,
                    )
                }
            }
        }
    };
    let custom_metadata = (!metadata.is_empty()).then(|| metadata_to_fb(&mut fbb, metadata));
    let message = Message::create(
        &mut fbb,
        &MessageArgs {
            version: layout.version,
            header_type,
            header: Some(header),
            bodyLength: body_len,
            custom_metadata,
        },
    );
    fbb.finish(message, None);
    match (layout.counts, kind) {
        (Counts::Polars, Kind::Part(part)) if part.views > 0 => {
            framed(&polars_counts(fbb.finished_data()))
        }
        _ => framed(fbb.finished_data()),
    }
}

fn footer_bytes(layout: &Layout, dictionaries: &[Block], batches: &[Block]) -> Vec<u8> {
    let mut fbb = IpcSchemaEncoder::new().schema_to_fb(&Schema::empty());
    fbb.reset();
    let mut tracker = DictionaryTracker::new(true);
    let schema = IpcSchemaEncoder::new()
        .with_dictionary_tracker(&mut tracker)
        .schema_to_fb_offset(&mut fbb, &layout.schema);
    let dictionaries = fbb.create_vector(dictionaries);
    let batches = fbb.create_vector(batches);
    let footer = Footer::create(
        &mut fbb,
        &FooterArgs {
            version: layout.version,
            schema: Some(schema),
            dictionaries: Some(dictionaries),
            recordBatches: Some(batches),
            custom_metadata: None,
        },
    );
    fbb.finish(footer, None);
    fbb.finished_data().to_vec()
}

pub(super) fn assemble(layout: &Layout) -> Vec<u8> {
    let mut out = b"ARROW1\0\0".to_vec();
    out.extend(message_bytes(layout, &Kind::Schema, &[], 0));
    let mut dictionaries = Vec::new();
    let mut batches = Vec::new();
    let ordered = layout
        .parts
        .iter()
        .filter(|part| part.dictionary.is_some())
        .chain(layout.parts.iter().filter(|part| part.dictionary.is_none()));
    for part in ordered {
        let (body, spans) = body_of(part);
        let message = message_bytes(layout, &Kind::Part(part), &spans, body.len() as i64);
        let block = Block::new(out.len() as i64, message.len() as i32, body.len() as i64);
        out.extend(message);
        out.extend(body);
        match part.dictionary {
            Some(_) => dictionaries.push(block),
            None => batches.push(block),
        }
    }
    out.extend([0u8; 4]);
    let footer = footer_bytes(layout, &dictionaries, &batches);
    out.extend_from_slice(&footer);
    out.extend_from_slice(&(footer.len() as i32).to_le_bytes());
    out.extend_from_slice(b"ARROW1");
    out
}
