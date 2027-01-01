use std::io::Write;
use std::path::Path;

use crate::cancel::{self, ConversionCancellation};
use crate::convert::resources::memory_share;
use crate::font::{self, FontFormat, FontLimits};
use crate::format::{allowed_outputs, InputFormat, SheetSelector};
use crate::note::{split_notes, Note, NoteDetail, NoteKind};
use crate::progress::Progress;
use crate::IqlebError;

use super::{
    check_output_compression, output_len, preflight_output_directory, resolves_to_same_file,
    ConvertOptions, ConvertReport, OnExisting, TempOutput,
};

fn member_index(
    input: &Path,
    selector: Option<&SheetSelector>,
    count: usize,
) -> Result<(usize, Option<Note>), IqlebError> {
    let (index, chosen) = match selector {
        Some(SheetSelector::Index(i) | SheetSelector::Numeric { index: i, .. }) => (*i, false),
        Some(SheetSelector::Name(name)) => {
            return Err(IqlebError::InvalidPageSelector {
                given: name.clone(),
            })
        }
        None | Some(SheetSelector::All) => (0, count > 1),
    };
    if index >= count {
        return Err(IqlebError::FrameIndexOutOfRange {
            path: input.display().to_string(),
            index,
            count,
        });
    }
    let note = chosen.then(|| {
        Note::new(
            format!(
                "'{}' holds {count} fonts; converted the first. Another font can be chosen by \
                 number (--page N for one of them or --page all for every font on the \
                 command line).",
                input.display()
            ),
            NoteDetail {
                count: Some(count as u64),
                ..NoteDetail::new(NoteKind::FontMemberChosen)
            },
        )
    });
    Ok((index, note))
}

const STEPS: u64 = 4;

fn report(progress: &mut impl FnMut(Progress), input_bytes: u64, step: u64) {
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes / STEPS * step),
        total_bytes: input_bytes,
        total_rows: None,
    });
}

pub(super) fn convert_font_file(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let unsupported = || IqlebError::UnsupportedConversion {
        from: format,
        to: options.to,
    };
    if !allowed_outputs(format).contains(&options.to) {
        return Err(unsupported());
    }
    let target = FontFormat::from_output(options.to).ok_or_else(unsupported)?;
    check_output_compression(output, options.to)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let limits = FontLimits::for_budget(memory_share());
    limits
        .check_total(input_bytes)
        .map_err(|e| e.into_iqleb(input))?;
    report(&mut progress, input_bytes, 0);
    cancellation.checkpoint(input, cancel::DECODE)?;
    let data = std::fs::read(input).map_err(|e| IqlebError::io(input, e))?;
    let names_collection = matches!(format, InputFormat::Ttc | InputFormat::Otc);
    let (parsed, chosen) = if names_collection && !font::holds_single_font(&data) {
        let collection = font::read_collection(&data, &limits).map_err(|e| e.into_iqleb(input))?;
        let (index, chosen) = member_index(input, options.sheet.as_ref(), collection.len())?;
        let member = font::read_member(&data, &collection, index, &limits)
            .map_err(|e| e.into_iqleb(input))?;
        (member, chosen)
    } else if format == InputFormat::Eot && font::detect(&data).is_none() {
        let parsed = font::read_eot(&data, &limits).map_err(|e| e.into_iqleb(input))?;
        (parsed, None)
    } else {
        if names_collection {
            member_index(input, options.sheet.as_ref(), 1)?;
        }
        let (_, parsed) = font::read_font(&data, &limits).map_err(|e| e.into_iqleb(input))?;
        (parsed, None)
    };
    drop(data);
    report(&mut progress, input_bytes, 1);
    cancellation.checkpoint(input, cancel::TRANSFORM)?;
    let notes = font::dropped_notes(&parsed, target);
    if options.fail_on_loss && !notes.is_empty() {
        return Err(IqlebError::FidelityLoss {
            output: output.display().to_string(),
            kinds: notes
                .iter()
                .map(|note| note.code())
                .collect::<Vec<_>>()
                .join(", "),
            advice: String::new(),
        });
    }
    report(&mut progress, input_bytes, 2);
    cancellation.checkpoint(input, cancel::ENCODE)?;
    let bytes = font::write_font(&parsed, target).map_err(|e| e.into_iqleb(output))?;
    drop(parsed);
    preflight_output_directory(output)?;
    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(temp.path())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    file.write_all(&bytes)
        .and_then(|()| file.flush())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    drop(file);
    report(&mut progress, input_bytes, 3);
    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    report(&mut progress, input_bytes, STEPS);
    let (notes, note_details) = split_notes(
        notes
            .iter()
            .map(|note| Note::new(note.text(), note.detail()))
            .chain(chosen),
    );
    Ok(ConvertReport {
        sheets: Vec::new(),
        rows: 0,
        input_bytes,
        output_bytes: output_len(output)?,
        notes,
        note_details,
        document: None,
        verification: None,
        image: None,
    })
}
