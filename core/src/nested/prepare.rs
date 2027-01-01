use arrow::array::{Array, ArrayRef, AsArray};
use arrow::datatypes::{DataType, Schema};
use std::path::Path;
use std::sync::atomic::Ordering;

use super::empty_struct::{empty_struct_note, empty_structs_as_text};
use super::flatten::flatten_source;
use super::non_finite::{self, ColumnTally};
use crate::format::OutputFormat;
use crate::note::columns::counted_columns_note;
use crate::note::{listed, quoted};
use crate::read::dimensions::counted;
use crate::read::{stata, xpt, BatchSource};
use crate::{Note, NoteDetail, NoteKind};

pub(crate) fn format_holds_nesting(to: OutputFormat) -> bool {
    match to {
        OutputFormat::Parquet
        | OutputFormat::Arrow
        | OutputFormat::Json
        | OutputFormat::Jsonl
        | OutputFormat::Msgpack
        | OutputFormat::Bson
        | OutputFormat::Cbor
        | OutputFormat::Geojson
        | OutputFormat::Gpx
        | OutputFormat::Kml
        | OutputFormat::Kmz => true,
        OutputFormat::Csv
        | OutputFormat::Tsv
        | OutputFormat::Psv
        | OutputFormat::DelimitedText
        | OutputFormat::Xlsx
        | OutputFormat::Ods => false,

        OutputFormat::Docx
        | OutputFormat::Markdown
        | OutputFormat::PlainText
        | OutputFormat::Html
        | OutputFormat::Epub
        | OutputFormat::Pptx
        | OutputFormat::Odt
        | OutputFormat::Png
        | OutputFormat::Jpeg
        | OutputFormat::Bmp
        | OutputFormat::Tiff
        | OutputFormat::Webp
        | OutputFormat::Gif
        | OutputFormat::Tga
        | OutputFormat::Pnm
        | OutputFormat::Qoi
        | OutputFormat::Ico
        | OutputFormat::Icns
        | OutputFormat::Wav
        | OutputFormat::Aiff
        | OutputFormat::Flac
        | OutputFormat::M4a
        | OutputFormat::Caf
        | OutputFormat::Au
        | OutputFormat::Srt
        | OutputFormat::Vtt
        | OutputFormat::Ass
        | OutputFormat::Ssa
        | OutputFormat::Ttml
        | OutputFormat::Sbv
        | OutputFormat::MicroDvd
        | OutputFormat::Lrc
        | OutputFormat::Zip
        | OutputFormat::Tar
        | OutputFormat::TarGz
        | OutputFormat::Gz
        | OutputFormat::TarZst
        | OutputFormat::TarXz
        | OutputFormat::TarBz2
        | OutputFormat::Zst
        | OutputFormat::Xz
        | OutputFormat::Bz2
        | OutputFormat::Lz4
        | OutputFormat::SevenZ
        | OutputFormat::Mp4
        | OutputFormat::Mov
        | OutputFormat::Mkv
        | OutputFormat::Webm
        | OutputFormat::ThreeGp
        | OutputFormat::ThreeG2
        | OutputFormat::M4v
        | OutputFormat::Ttf
        | OutputFormat::Otf
        | OutputFormat::Woff
        | OutputFormat::Woff2
        | OutputFormat::Stl
        | OutputFormat::Obj
        | OutputFormat::Ply
        | OutputFormat::Pdf => {
            unreachable!("non-tabular outputs never enter the Arrow write path")
        }
    }
}

#[derive(Default)]
pub(crate) struct Tallies {
    empty_strings: ColumnTally,
    non_finite: ColumnTally,
}

impl Tallies {
    pub(crate) fn notes(&self) -> Vec<Note> {
        let reason = "JSON has no number for them, so a reader of those cells cannot tell the float from the string";
        non_finite::note(self.non_finite.affected(), " inside nested values", reason)
            .into_iter()
            .chain(empty_strings_note(self.empty_strings.affected()))
            .collect()
    }
}

fn empty_strings_note(affected: Vec<(String, u64)>) -> Option<Note> {
    counted_columns_note(affected, NoteKind::EmptyStringsAsNull, |total, listed| {
        format!(
            "Wrote {} as empty cells in {listed}; this format cannot tell them from null, so they read back as null.",
            counted(total, "empty string")
        )
    })
}

fn tally_empty_strings(source: BatchSource) -> (BatchSource, ColumnTally) {
    let tally = ColumnTally::new(&source.schema);
    let shared = tally.counter();
    let batches = source.batches.inspect(move |batch| {
        if let Ok(batch) = batch {
            for (count, array) in shared.iter().zip(batch.columns()) {
                count.fetch_add(empty_strings(array), Ordering::Relaxed);
            }
        }
    });
    let source = BatchSource {
        batches: Box::new(batches),
        ..source
    };
    (source, tally)
}

fn empty_strings(array: &ArrayRef) -> u64 {
    let empty = |values: &mut dyn Iterator<Item = Option<&str>>| {
        values.flatten().filter(|value| value.is_empty()).count() as u64
    };
    match array.data_type() {
        DataType::Utf8 => empty(&mut array.as_string::<i32>().iter()),
        DataType::LargeUtf8 => empty(&mut array.as_string::<i64>().iter()),
        DataType::Utf8View => empty(&mut array.as_string_view().iter()),
        DataType::Dictionary(_, values)
            if matches!(
                **values,
                DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View
            ) =>
        {
            arrow::compute::cast(array, values)
                .map(|decoded| empty_strings(&decoded))
                .unwrap_or(0)
        }
        _ => 0,
    }
}

const LABEL_KEYS: [&str; 3] = [
    stata::VARIABLE_LABEL_KEY,
    stata::VALUE_LABELS_KEY,
    xpt::VARIABLE_LABEL_KEY,
];

fn labels_left_out(schema: &Schema) -> Option<Note> {
    let columns: Vec<String> = schema
        .fields()
        .iter()
        .filter(|field| {
            LABEL_KEYS
                .iter()
                .any(|key| field.metadata().contains_key(*key))
        })
        .map(|field| field.name().clone())
        .collect();
    if columns.is_empty() {
        return None;
    }
    let count = columns.len() as u64;
    Some(Note::new(
        format!(
            "Left out the labels of {} ({}); only the stored values are written. Parquet and Arrow IPC output keep labels.",
            counted(count, "column"),
            listed(columns.iter().map(|c| quoted(c)), ", ")
        ),
        NoteDetail {
            count: Some(count),
            columns,
            ..NoteDetail::new(NoteKind::LabelsLeftOut)
        },
    ))
}

pub(crate) fn prepare_for(
    source: BatchSource,
    path: &Path,
    to: OutputFormat,
) -> (BatchSource, Vec<Note>, Tallies) {
    let mut notes = Vec::from_iter(source.note.clone().and_then(|note| match to {
        OutputFormat::Xlsx => note.without_decimal_text_changes(),
        _ => Some(note),
    }));
    if !matches!(to, OutputFormat::Parquet | OutputFormat::Arrow) {
        notes.extend(labels_left_out(&source.schema));
    }
    let mut tallies = Tallies::default();
    let source = match to {
        OutputFormat::Parquet => {
            let (source, columns) = empty_structs_as_text(source, path);
            notes.extend(empty_struct_note(&columns));
            source
        }
        to if format_holds_nesting(to) => source,
        OutputFormat::Ods => {
            let (source, non_finite) = flatten_source(source, path);
            tallies.non_finite = non_finite;
            source
        }
        _ => {
            let (source, non_finite) = flatten_source(source, path);
            let (source, empty_strings) = tally_empty_strings(source);
            tallies.non_finite = non_finite;
            tallies.empty_strings = empty_strings;
            source
        }
    };
    (source, notes, tallies)
}
