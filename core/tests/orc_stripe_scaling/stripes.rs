use arrow::array::{Int64Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use orc_rust::proto;
use orc_rust::ArrowWriterBuilder;
use prost::Message;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn write_single_stripe(path: &Path) {
    let schema = Arc::new(Schema::new(vec![Field::new("id", DataType::Int64, false)]));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(Int64Array::from(vec![7])) as _],
    )
    .expect("valid ORC test batch");
    let file = File::create(path).expect("create ORC fixture");
    let mut writer = ArrowWriterBuilder::new(file, schema)
        .try_build()
        .expect("create ORC writer");
    writer.write(&batch).expect("write ORC batch");
    writer.close().expect("close ORC fixture");
}

pub fn write_stripes(path: &Path, stripes: usize) -> (usize, usize) {
    let single = path.with_extension("single.orc");
    write_single_stripe(&single);
    let bytes = std::fs::read(&single).expect("read ORC fixture");
    let postscript_start = bytes.len() - 1 - *bytes.last().unwrap() as usize;
    let mut postscript = proto::PostScript::decode(&bytes[postscript_start..bytes.len() - 1])
        .expect("decode ORC postscript");
    let footer_start = postscript_start - postscript.footer_length.unwrap() as usize;
    let metadata_start = footer_start - postscript.metadata_length.unwrap() as usize;
    let mut footer =
        proto::Footer::decode(&bytes[footer_start..postscript_start]).expect("decode ORC footer");
    let mut metadata =
        proto::Metadata::decode(&bytes[metadata_start..footer_start]).expect("decode ORC metadata");

    let stripe = footer.stripes[0].clone();
    let stripe_len = stripe.index_length() + stripe.data_length() + stripe.footer_length();
    let stripe_bytes = &bytes[3..3 + stripe_len as usize];
    let rows = stripe.number_of_rows();

    let mut packed = b"ORC".to_vec();
    for _ in 0..stripes {
        packed.extend_from_slice(stripe_bytes);
    }
    footer.stripes = (0..stripes as u64)
        .map(|k| proto::StripeInformation {
            offset: Some(3 + k * stripe_len),
            ..stripe.clone()
        })
        .collect();
    footer.number_of_rows = Some(rows * stripes as u64);
    footer.content_length = Some(stripe_len * stripes as u64);
    let statistics = metadata.stripe_stats.first().cloned();
    metadata.stripe_stats = statistics
        .map(|statistics| vec![statistics; stripes])
        .unwrap_or_default();

    let metadata_bytes = metadata.encode_to_vec();
    let footer_bytes = footer.encode_to_vec();
    postscript.metadata_length = Some(metadata_bytes.len() as u64);
    postscript.footer_length = Some(footer_bytes.len() as u64);
    let postscript_bytes = postscript.encode_to_vec();
    packed.extend(metadata_bytes);
    packed.extend(footer_bytes);
    packed.extend(&postscript_bytes);
    packed.push(postscript_bytes.len() as u8);
    std::fs::write(path, packed).expect("write ORC fixture");
    (stripe_len as usize, stripe.footer_length() as usize)
}
