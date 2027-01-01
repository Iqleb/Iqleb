//! Conversion orchestration and output helpers.

pub(crate) mod admission;
mod archive;
mod audio;
mod comic;
mod deck_image;
pub(crate) mod document_errors;
mod documents;
mod entry;
mod font;
mod guarded;
mod image;
mod mail;
mod markup;
mod model;
mod options;
mod output_identity;
mod output_path;
mod pdf_epub;
mod pdf_html;
mod pdf_markdown;
mod pdf_pptx;
mod pdf_tables;
mod pipeline;
pub(crate) mod presentation;
mod presentation_pptx;
mod recovery;
pub(crate) mod resources;
mod run;
mod scan;
mod split_plan;
mod stream;
pub(crate) mod subtitle;
mod table_markdown;
mod table_pdf;
mod temp_output;
mod video;
mod video_audio;
pub use resources::{
    invalid_tuning_environment, map_conversions, process_resources, ResourceArbiter, ResourceUsage,
};

#[cfg(test)]
use crate::cancel::ConversionCancellation;
#[cfg(test)]
use crate::format::{CsvOptions, InputFormat, OutputFormat};
#[cfg(test)]
use crate::rich_content::{DocxReadError, DocxWriteError, PdfToDocxError};
#[cfg(test)]
use crate::{read, IqlebError};
#[cfg(test)]
use arrow::record_batch::RecordBatch;
#[cfg(test)]
use document_errors::{map_docx_read_error, map_docx_write_error, map_pdf_to_docx_error};
#[cfg(test)]
use output_path::reservation_failure;
#[cfg(test)]
use std::io::Write;
#[cfg(test)]
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::Ordering;
#[cfg(test)]
use std::sync::Arc;
#[cfg(all(test, unix))]
use temp_output::STAGING_PATH_LIMIT;
#[cfg(test)]
use temp_output::{publish_failure, staging_name};

pub use audio::audio_self_conversion;
pub use documents::convert_pdf_to_docx_on_existing;
pub(crate) use mail::{check_mailbox_selector, mailbox_message_sheets, read_mail_document};
pub(crate) use markup::read_markup_document;
pub use options::{
    ConvertOptions, ConvertReport, DocumentConversionFidelity, DocumentConversionReport,
    ImageReport, OnExisting, SheetReport, TableSplit, DEFAULT_ROW_GROUP_SIZE, MAX_ROW_GROUP_SIZE,
    MIN_ROW_GROUP_SIZE,
};
pub use output_identity::output_identity;
pub(crate) use output_path::{
    check_output_compression, output_len, preflight_output_directory, resolves_to_same_file,
};
pub use output_path::{
    check_output_is_not_input, output_path_exists, output_path_has_trailing_separator,
    validate_output_path,
};
pub use pipeline::{pipelined, PIPELINE_DEPTH};
pub(crate) use pipeline::{reader_panic_message, text_parquet_jobs, MAX_PARQUET_ENCODE_JOBS};
pub use split_plan::{plan_split, PlannedSheet, SplitPlan};
pub use temp_output::{watch_replaced, TempOutput};
pub use video_audio::check_video_to_audio;

pub use iqleb_image::{
    ImageOptions, PngPreset, SvgSize, DEFAULT_QUALITY as DEFAULT_IMAGE_QUALITY,
    MAX_QUALITY as MAX_IMAGE_QUALITY, MIN_QUALITY as MIN_IMAGE_QUALITY,
};

pub(crate) use archive::archive_input_format;
pub(crate) use comic::comic_input_format;
pub use entry::{
    convert, convert_on_existing, convert_to_writer, convert_to_writer_with_cancellation,
    convert_with, convert_with_cancellation, convert_with_resources,
};
pub(crate) use pdf_tables::pdf_table_sheets;
pub(crate) use recovery::recovery_note;
pub use table_pdf::estimate_table_pdf_pages;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod widen_reread_tests;

#[cfg(test)]
mod changed_input_tests;

#[cfg(test)]
mod publish_refusal_tests;

#[cfg(test)]
mod output_identity_tests;

#[cfg(test)]
mod output_len_tests;

#[cfg(test)]
mod concurrency_tests;

#[cfg(test)]
mod cancellation_tests;

#[cfg(test)]
mod docx_open_file_limit_tests;

#[cfg(test)]
mod docx_refusal_path_tests;

#[cfg(test)]
mod refusal_tag_tests;
