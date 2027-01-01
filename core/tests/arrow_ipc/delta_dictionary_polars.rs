use super::legacy_messages::{assemble, Counts, Layout, Part};
use crate::common::write_file;
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::MetadataVersion;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::collections::HashMap;

fn views(texts: &[String]) -> Vec<u8> {
    texts
        .iter()
        .flat_map(|text| {
            let mut view = (text.len() as u32).to_le_bytes().to_vec();
            view.extend_from_slice(text.as_bytes());
            view.resize(16, 0);
            view
        })
        .collect()
}

fn dictionary_part(delta: bool, texts: &[String]) -> Part {
    Part {
        views: 1,
        dictionary: Some(0),
        delta,
        rows: texts.len() as i64,
        nodes: vec![(texts.len() as i64, 0)],
        buffers: vec![Vec::new(), views(texts)],
        compression: None,
        metadata: HashMap::new(),
    }
}

fn indices(keys: &[u8]) -> Part {
    Part {
        views: 0,
        dictionary: None,
        delta: false,
        rows: keys.len() as i64,
        nodes: vec![(keys.len() as i64, 0)],
        buffers: vec![Vec::new(), keys.to_vec()],
        compression: None,
        metadata: HashMap::new(),
    }
}

fn chain(deltas: usize, per_delta: usize, counts: Counts) -> Vec<u8> {
    #[allow(deprecated)]
    let field = Field::new_dict(
        "c",
        DataType::Dictionary(Box::new(DataType::Int8), Box::new(DataType::Utf8View)),
        false,
        0,
        false,
    );
    let mut parts = vec![dictionary_part(false, &texts(0, per_delta))];
    for step in 1..deltas {
        parts.push(dictionary_part(true, &texts(step, per_delta)));
    }
    parts.push(indices(&[0, 1, 2]));
    assemble(&Layout {
        version: MetadataVersion::V5,
        schema: Schema::new(vec![field]),
        schema_message_metadata: HashMap::new(),
        parts,
        counts,
    })
}

fn texts(step: usize, count: usize) -> Vec<String> {
    (0..count).map(|n| format!("v{step}_{n}")).collect()
}

fn outcome(data: &[u8]) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "chain.arrow", data);
    let output = dir.path().join("out.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {})
        .map_err(|e| {
            e.to_string()
                .replace(&dir.path().display().to_string(), "<dir>")
        })
        .map(|_| std::fs::read_to_string(output).unwrap())
}

#[test]
fn a_delta_chain_with_the_polars_variadic_counts_converts_as_the_aligned_one_does() {
    let aligned = outcome(&chain(3, 4, Counts::Aligned)).unwrap();
    assert_eq!(aligned.lines().count(), 3);
    assert_eq!(outcome(&chain(3, 4, Counts::Polars)), Ok(aligned));
}

#[test]
fn a_polars_delta_chain_past_the_bound_is_refused_and_one_below_it_converts() {
    let long = outcome(&chain(2500, 600, Counts::Polars)).unwrap_err();
    assert!(long.contains("delta dictionary copying"), "{long}");
    let aligned = outcome(&chain(2500, 600, Counts::Aligned)).unwrap_err();
    assert_eq!(long, aligned);
    assert!(outcome(&chain(200, 600, Counts::Polars)).is_ok());
}
