use std::path::Path;

use crate::archive::{self, ArchiveFormat, ArchiveLimits};
use crate::cancel::ConversionCancellation;
use crate::comic;
use crate::convert::resources::{image_decode_bytes, memory_share};
use crate::detail::Detail;
use crate::format::{allowed_outputs, InputFormat, OutputFormat};
use crate::image_pdf::{write_pdf_with, PdfExtras};
use crate::progress::Progress;
use crate::{IqlebError, Note, NoteDetail, NoteKind, Ours};

use super::{
    check_output_compression, resolves_to_same_file, ConvertOptions, ConvertReport, OnExisting,
};

pub(crate) fn comic_input_format(
    input: &Path,
    format: InputFormat,
) -> Result<ArchiveFormat, IqlebError> {
    let declared = match format {
        InputFormat::Cb7 => ArchiveFormat::SevenZ,
        _ => ArchiveFormat::Zip,
    };
    match archive::detect(input).map_err(|error| IqlebError::io(input, error))? {
        None => Ok(declared),
        Some(found @ (ArchiveFormat::Zip | ArchiveFormat::SevenZ)) => Ok(found),
        Some(_) => Err(IqlebError::read_detail(
            input,
            Detail::media_refused("it is not a ZIP or 7z archive of page images"),
        )),
    }
}

fn ignored_note(count: u64) -> Note {
    Note::new(
        format!("{count} archive entries are not page images and were left out of the PDF."),
        NoteDetail {
            count: Some(count),
            ..NoteDetail::new(NoteKind::ComicEntriesIgnored)
        },
    )
}

fn page_in_book(input: &Path, entries: &[String], index: usize) -> String {
    format!(
        "{} (page {}, {})",
        input.display(),
        index + 1,
        entries[index]
    )
}

fn name_page_by_archive(
    error: IqlebError,
    input: &Path,
    pages: &[&Path],
    entries: &[String],
) -> IqlebError {
    let IqlebError::InvalidData {
        path,
        expected,
        detail,
    } = error
    else {
        return (0..pages.len()).fold(error, |error, index| {
            error.with_path(
                pages[index],
                Path::new(&page_in_book(input, entries, index)),
            )
        });
    };
    let Some(index) = pages
        .iter()
        .position(|page| page.display().to_string() == path)
    else {
        return IqlebError::InvalidData {
            path,
            expected,
            detail,
        };
    };
    let detail = match detail {
        Detail::Ours(ours) => Detail::ours(match *ours {
            Ours::ImageHoldsOtherFormat { actual, extension } => Ours::ComicPageHoldsOtherFormat {
                entry: entries[index].clone(),
                actual,
                extension,
            },
            other => other,
        }),
        other => other,
    };
    IqlebError::InvalidData {
        path: format!("{} (page {})", input.display(), index + 1),
        expected,
        detail,
    }
}

pub(super) fn convert_comic_file(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    if options.to != OutputFormat::Pdf || !allowed_outputs(format).contains(&options.to) {
        return Err(IqlebError::UnsupportedConversion {
            from: format,
            to: options.to,
        });
    }
    if options.sheet.is_some() {
        return Err(IqlebError::WriteFailed {
            path: output.display().to_string(),
            detail: Detail::media_refused(
                "a comic archive puts every page image in the PDF, so no page can be chosen (--page on the command line)",
            ),
        });
    }
    check_output_compression(output, OutputFormat::Pdf)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    let source = comic_input_format(input, format)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|error| IqlebError::io(input, error))?
        .len();
    progress(Progress {
        rows: 0,
        bytes_read: Some(0),
        total_bytes: input_bytes,
        total_rows: None,
    });
    let book = comic::unpack(
        input,
        output,
        source,
        &ArchiveLimits::default(),
        cancellation,
    )?;
    let page_name = |index| page_in_book(input, &book.entries, index);
    let extras = PdfExtras {
        title: book.info.title.clone().or_else(|| book.info.series.clone()),
        author: book.info.writer.clone(),
        subject: book.info.series.clone(),
        right_to_left: book.info.right_to_left,
        page_name: &page_name,
        notes: (book.ignored > 0)
            .then(|| ignored_note(book.ignored))
            .into_iter()
            .collect(),
    };
    let pages: Vec<&Path> = book.pages.iter().map(|page| page.as_path()).collect();
    if let Some((index, needed)) = pages
        .iter()
        .map(|page| image_decode_bytes(page, OutputFormat::Pdf))
        .enumerate()
        .max_by_key(|(_, needed)| *needed)
        .filter(|(_, needed)| *needed > memory_share())
    {
        return Err(IqlebError::NeedsMemory {
            path: page_in_book(input, &book.entries, index),
            detail: crate::Detail::media_refused(format!(
                "this page image needs about {needed} bytes to decode, above the {} byte memory budget",
                memory_share()
            )),
        });
    }
    let mut report = write_pdf_with(
        &pages,
        output,
        options,
        on_existing,
        cancellation,
        &mut progress,
        Some(&extras),
    )
    .map_err(|error| name_page_by_archive(error, input, &pages, &book.entries))?;
    report.input_bytes = input_bytes;
    drop(book);
    Ok(report)
}
