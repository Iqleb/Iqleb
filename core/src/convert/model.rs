use std::io::{Read, Write};
use std::path::Path;

use crate::cancel::{self, ConversionCancellation};
use crate::convert::resources::memory_share;
use crate::format::{allowed_outputs, InputFormat};
use crate::model::{
    attach_material_library, estimated_output_bytes, model_notes, read_model, write_model, Cancel,
    Model, ModelError, ModelFormat, ModelLimits, MAX_SIBLING_BYTES,
};
use crate::note::{split_notes, Note};
use crate::progress::Progress;
use crate::IqlebError;

use super::{
    check_output_compression, output_len, preflight_output_directory, resolves_to_same_file,
    ConvertOptions, ConvertReport, OnExisting, TempOutput,
};

const STEPS: u64 = 4;

fn report(progress: &mut impl FnMut(Progress), input_bytes: u64, step: u64) {
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes / STEPS * step),
        total_bytes: input_bytes,
        total_rows: None,
    });
}

fn read_bounded(path: &Path, limit: u64) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::metadata(path) {
        Ok(found) if found.is_file() => {}
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    }
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !file.metadata()?.is_file() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(limit.min(MAX_SIBLING_BYTES) + 1)
        .read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

fn read_sibling(
    directory: &Path,
    name: &str,
    limits: &ModelLimits,
) -> Result<Option<Vec<u8>>, ModelError> {
    let path = directory.join(name);
    let Some(bytes) = read_bounded(&path, limits.sibling_bytes)? else {
        return Ok(None);
    };
    let read = bytes.len() as u64;
    let size = if read > limits.sibling_bytes {
        std::fs::metadata(&path).map_or(read, |found| found.len().max(read))
    } else {
        read
    };
    limits.check_sibling(name, size)?;
    Ok(Some(bytes))
}

fn stage(output: &Path, bytes: &[u8]) -> Result<TempOutput, IqlebError> {
    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_foreign(output, e))?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(temp.path())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    file.write_all(bytes)
        .and_then(|()| file.flush())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    Ok(temp)
}

fn commit_outputs(
    temp: TempOutput,
    sibling: Option<TempOutput>,
    output: &Path,
    library: &Path,
    on_existing: OnExisting,
) -> Result<(), IqlebError> {
    match sibling {
        Some(sibling) if on_existing == OnExisting::Refuse => {
            sibling.commit_with(library, on_existing)?;
            temp.commit_with(output, on_existing).inspect_err(|_| {
                let _ = std::fs::remove_file(library);
            })
        }
        Some(sibling) => {
            temp.commit_with(output, on_existing)?;
            if on_existing == OnExisting::Replace || library.symlink_metadata().is_err() {
                sibling.commit_with(library, on_existing)?;
            }
            Ok(())
        }
        None => temp.commit_with(output, on_existing),
    }
}

fn load_model(
    source: ModelFormat,
    data: Vec<u8>,
    directory: Option<&Path>,
    limits: &ModelLimits,
    control: &Cancel,
) -> Result<Model, ModelError> {
    let mut model = read_model(source, &data, limits, control)?;
    drop(data);
    attach_material_library(
        &mut model,
        |name| directory.map_or(Ok(None), |directory| read_sibling(directory, name, limits)),
        limits,
        control,
    )?;
    Ok(model)
}

pub(super) fn convert_model_file(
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
    let source = ModelFormat::from_input(format).ok_or_else(unsupported)?;
    let target = ModelFormat::from_output(options.to).ok_or_else(unsupported)?;
    check_output_compression(output, options.to)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let limits = ModelLimits::for_budget(memory_share());
    limits
        .check_input(input_bytes)
        .map_err(|e| e.into_iqleb(input, cancel::DECODE))?;
    report(&mut progress, input_bytes, 0);
    cancellation.checkpoint(input, cancel::DECODE)?;
    let data = std::fs::read(input).map_err(|e| IqlebError::io(input, e))?;
    let is_cancelled = || cancellation.is_cancelled();
    let control = Cancel::when(&is_cancelled);
    let directory = (!options.input_stands_alone).then(|| input.parent().unwrap_or(Path::new(".")));
    let model = load_model(source, data, directory, &limits, &control)
        .map_err(|e| e.into_iqleb(input, cancel::DECODE))?;
    report(&mut progress, input_bytes, 1);
    cancellation.checkpoint(input, cancel::TRANSFORM)?;
    let notes = model_notes(&model, target);
    if options.fail_on_loss && notes.iter().any(|note| note.detail().kind.is_loss()) {
        return Err(IqlebError::FidelityLoss {
            output: output.display().to_string(),
            kinds: notes
                .iter()
                .filter(|note| note.detail().kind.is_loss())
                .map(|note| note.code())
                .collect::<Vec<_>>()
                .join(", "),
            advice: String::new(),
        });
    }
    report(&mut progress, input_bytes, 2);
    cancellation.checkpoint(input, cancel::ENCODE)?;
    let library = output.with_extension("mtl");
    let library_name = library
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    limits
        .check_output(estimated_output_bytes(&model, target))
        .map_err(|e| e.into_iqleb(output, cancel::ENCODE))?;
    let written = write_model(&model, target, &library_name, &control)
        .map_err(|e| e.into_iqleb(output, cancel::ENCODE))?;
    drop(model);
    preflight_output_directory(output)?;
    let temp = stage(output, &written.bytes)?;
    let sibling = written
        .material_library
        .as_deref()
        .map(|bytes| stage(&library, bytes))
        .transpose()?;
    report(&mut progress, input_bytes, 3);
    cancellation.checkpoint(output, cancel::COMMIT)?;
    commit_outputs(temp, sibling, output, &library, on_existing)?;
    report(&mut progress, input_bytes, STEPS);
    let (notes, note_details) = split_notes(
        notes
            .iter()
            .map(|note| Note::new(note.text(), note.detail())),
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

#[cfg(test)]
mod tests;
