use super::support::*;
use arrow::array::{Int64Array, RecordBatch, StringArray};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::Path;
use std::sync::Arc;

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn plain_words(message: &str) -> bool {
    ![
        "\n",
        "\t",
        "Range [",
        "position",
        "verifying",
        "out of bounds",
    ]
    .iter()
    .any(|raw| message.contains(raw))
}

fn named_rows() -> RecordBatch {
    RecordBatch::try_from_iter(vec![
        (
            "id",
            Arc::new(Int64Array::from_iter_values(0..40)) as arrow::array::ArrayRef,
        ),
        (
            "name",
            Arc::new(StringArray::from_iter_values(
                (0..40).map(|i| format!("name{i}")),
            )) as arrow::array::ArrayRef,
        ),
    ])
    .unwrap()
}

fn stream_bytes(batch: &RecordBatch) -> Vec<u8> {
    let mut out = Vec::new();
    let mut writer = arrow::ipc::writer::StreamWriter::try_new(&mut out, &batch.schema()).unwrap();
    writer.write(batch).unwrap();
    writer.finish().unwrap();
    drop(writer);
    out
}

#[test]
fn no_bit_flip_in_an_arrow_file_or_stream_is_refused_with_library_traces() {
    let batch = named_rows();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("m.arrow");
    let output = dir.path().join("o.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let mut damaged = 0;
    for data in [ipc_bytes(&batch, Default::default()), stream_bytes(&batch)] {
        let edges = (0..64).chain(data.len() - 256..data.len());
        for at in edges {
            for bit in 0..8 {
                let mut flipped = data.clone();
                flipped[at] ^= 1 << bit;
                std::fs::write(&input, &flipped).unwrap();
                let converted = convert(&input, &output, &options, |_| {});
                let inspected = iqleb_core::inspect(&input, None);
                for err in [converted.err(), inspected.err()].into_iter().flatten() {
                    let message = err.to_string();
                    assert!(plain_words(&message), "{at}:{bit}: {message}");
                    damaged += usize::from(message.contains("is damaged"));
                }
            }
        }
    }
    assert!(damaged > 100, "{damaged}");
}

#[test]
fn a_damaged_record_batch_message_is_refused_with_its_own_wording() {
    let batch = named_rows();
    let data = ipc_bytes(&batch, Default::default());
    let footer = arrow::ipc::root_as_footer(&data[footer_range(&data)]).unwrap();
    let block = footer.recordBatches().unwrap().get(0);
    let start = block.offset() as usize;
    let end = start + block.metaDataLength() as usize;
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("m.arrow");
    let mut messages = std::collections::BTreeSet::new();
    for at in start..end {
        for bit in 0..8 {
            let mut flipped = data.clone();
            flipped[at] ^= 1 << bit;
            std::fs::write(&input, &flipped).unwrap();
            if let Err(err) = iqleb_core::inspect(&input, None) {
                messages.insert(err.to_string());
            }
        }
    }
    let wording = "expected Arrow IPC (Feather): the metadata of a record batch in the Arrow IPC file is damaged";
    assert!(
        messages.iter().any(|message| message.ends_with(wording)),
        "{messages:?}"
    );
    assert!(
        messages.iter().all(|message| plain_words(message)),
        "{messages:?}"
    );
}

const LIBRARY_PREFIXES: [&str; 7] = [
    "Io error",
    "Ipc error",
    "Parser error",
    "Schema error",
    "Invalid argument error",
    "malformed file",
    "UNKNOWN",
];

#[test]
fn a_damaged_body_or_schema_is_refused_with_the_part_that_is_damaged() {
    let compressed = "a compressed buffer in the Arrow IPC file is damaged";
    let message = "the metadata of a record batch in the Arrow IPC file is damaged";
    let footer = "the footer or schema of the Arrow IPC file is damaged";
    let column_type = "a column in the schema has a type that Arrow does not define";
    let expected = [
        ("arrow-damaged-footer/footer_length_bit.arrow", footer),
        ("arrow-damaged-footer/version_field_bit.arrow", footer),
        ("arrow-damaged-body/m1.arrow", compressed),
        ("arrow-damaged-body/m2.arrow", compressed),
        ("arrow-damaged-body/m3.arrow", message),
        ("arrow-damaged-body/m4.arrow", footer),
        ("arrow-damaged-body/m5.arrow", column_type),
        ("arrow-damaged-body/m6.arrow", footer),
        ("arrow-damaged-body/m7.arrow", footer),
        ("arrow-damaged-body/compressed_length.arrow", compressed),
        ("arrow-damaged-body/compressed_short.arrow", compressed),
        ("arrow-damaged-body/codec.arrow", compressed),
        (
            "arrow-damaged-body/cut_short.arrow",
            "the file ends before a record batch does",
        ),
        (
            "arrow-damaged-body/byte_order.arrow",
            "the file was written with a byte order Iqleb does not read",
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    for (name, part) in expected {
        let input = fixture(name);
        let converted = convert(&input, &output, &options, |_| {}).unwrap_err();
        let inspected = iqleb_core::inspect(&input, None).unwrap_err();
        for err in [converted, inspected] {
            let text = err.to_string();
            assert_eq!(err.kind(), "invalid-data", "{name}: {text}");
            assert!(
                text.ends_with(&format!("expected Arrow IPC (Feather): {part}")),
                "{name}: {text}"
            );
            assert!(
                !LIBRARY_PREFIXES.iter().any(|prefix| text.contains(prefix)),
                "{name}: {text}"
            );
        }
        assert!(!output.exists(), "{name}");
    }
}

#[test]
fn an_arrow_stream_keeps_its_own_refusal() {
    let input = fixture("arrow-damaged-body/stream.arrow");
    let text = iqleb_core::inspect(&input, None).unwrap_err().to_string();
    assert!(
        text.contains("it is an Arrow IPC stream, and Iqleb reads the Arrow IPC file format"),
        "{text}"
    );
}

#[test]
fn no_byte_flip_in_a_compressed_arrow_file_is_refused_with_library_text() {
    let batch = named_rows();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("m.arrow");
    let mut compressed_refusals = 0;
    for codec in [
        arrow::ipc::CompressionType::ZSTD,
        arrow::ipc::CompressionType::LZ4_FRAME,
    ] {
        let options = arrow::ipc::writer::IpcWriteOptions::default()
            .try_with_compression(Some(codec))
            .unwrap();
        let data = ipc_bytes(&batch, options);
        let edges = (0..64).chain(data.len() - 400..data.len());
        for at in edges {
            for flip in [0x01u8, 0x40, 0x80] {
                let mut flipped = data.clone();
                flipped[at] ^= flip;
                std::fs::write(&input, &flipped).unwrap();
                if let Err(err) = iqleb_core::inspect(&input, None) {
                    let text = err.to_string();
                    assert!(
                        !LIBRARY_PREFIXES.iter().any(|prefix| text.contains(prefix)),
                        "{at}:{flip}: {text}"
                    );
                    compressed_refusals += usize::from(text.contains("compressed buffer"));
                }
            }
        }
    }
    assert!(compressed_refusals > 0);
}
