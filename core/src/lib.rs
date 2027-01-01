// Conversion engine.

#![doc = include_str!("../README.md")]
#![deny(unsafe_code)]
#![cfg_attr(
    not(feature = "unstable-api"),
    allow(dead_code, unused_imports, clippy::enum_variant_names)
)]

macro_rules! unstable_use {
    ($($path:tt)+) => {
        #[cfg(feature = "unstable-api")]
        pub use $($path)+;
        #[cfg(not(feature = "unstable-api"))]
        pub(crate) use $($path)+;
    };
}

#[cfg(feature = "addons")]
mod addon;
mod address_space;
pub mod archive;
pub mod audio;
mod batch;
mod binary;
mod cancel;
mod claim;
mod comic;
mod convert;
mod deck_image;
mod detail;
mod document_security;
mod error;
mod fanout;
pub mod font;
mod format;
#[cfg(feature = "fuzzing")]
pub mod fuzz;
mod hangup;
mod image;
mod image_icon;
mod image_pdf;
mod inspect;
mod interval;
mod iso_bmff;
#[cfg(feature = "unstable-api")]
pub mod model;
#[cfg(not(feature = "unstable-api"))]
mod model;
mod nested;
mod note;
mod output_check;
mod panic_scope;
mod peak_memory;
mod progress;
mod read;
pub mod rich_content;
mod scratch;
#[cfg(test)]
mod scratch_tests;
mod shared_archive;
#[cfg(feature = "unstable-api")]
pub mod slide_render;
#[cfg(not(feature = "unstable-api"))]
mod slide_render;
mod sniff;
mod stats;
#[cfg(feature = "unstable-api")]
pub mod subtitle;
#[cfg(not(feature = "unstable-api"))]
mod subtitle;
mod table_pdf;
unstable_use!(table_pdf::MAX_TABLE_PDF_PAGES);
#[cfg(test)]
mod test_support;
mod types;
mod value_verify;
mod verify;
pub mod video;
mod worker_fallback;
mod write;
#[cfg(test)]
mod write_failure_tests;

#[cfg(feature = "unstable-api")]
#[doc(hidden)]
pub mod footer_mutator;
#[cfg(not(feature = "unstable-api"))]
mod footer_mutator;
#[cfg(feature = "unstable-api")]
#[doc(hidden)]
pub mod walk_diff;
#[cfg(not(feature = "unstable-api"))]
mod walk_diff;
#[cfg(feature = "unstable-api")]
#[doc(hidden)]
pub mod ods_charge {
    pub const CELL_BYTES: u64 = crate::read::dimensions::ODS_CELL_BYTES;
    pub const STRING_BYTES: u64 = crate::read::dimensions::ODS_STRING_CELL_BYTES;
}
#[cfg(feature = "unstable-api")]
#[doc(hidden)]
pub mod teardown {
    pub use crate::convert::{pipelined, TempOutput, PIPELINE_DEPTH};
    pub use crate::read::BatchSource;
}

unstable_use!(address_space::share_arena_under_address_space_limit);
unstable_use!(batch::map_parallel);
pub use cancel::ConversionCancellation;
unstable_use!(claim::{
    allow_recreate, create_dir_usable, create_staged, lock_pending, recreatable,
    remove_if_abandoned, remove_live_claims, ClaimedFile, SweepGate,
});
pub use convert::{
    convert, convert_on_existing, convert_to_writer, convert_to_writer_with_cancellation,
    convert_with, convert_with_cancellation, convert_with_resources, output_path_exists,
    plan_split, process_resources, validate_output_path, ConvertOptions, ConvertReport,
    DocumentConversionFidelity, DocumentConversionReport, ImageOptions, ImageReport, OnExisting,
    PlannedSheet, PngPreset, ResourceArbiter, ResourceUsage, SheetReport, SplitPlan, SvgSize,
    TableSplit, DEFAULT_IMAGE_QUALITY, DEFAULT_ROW_GROUP_SIZE, MAX_IMAGE_QUALITY,
    MAX_ROW_GROUP_SIZE, MIN_IMAGE_QUALITY, MIN_ROW_GROUP_SIZE,
};
unstable_use!(convert::{
    audio_self_conversion, check_output_is_not_input, check_video_to_audio, convert_pdf_to_docx_on_existing,
    estimate_table_pdf_pages, invalid_tuning_environment, map_conversions, output_identity,
    output_path_has_trailing_separator, watch_replaced,
});
pub use deck_image::{DEFAULT_SLIDE_DPI, MAX_SLIDE_DPI, MIN_SLIDE_DPI};
unstable_use!(deck_image::{plan_deck_images, DeckPlan});
pub use detail::{
    Detail, JsonOpen, LegacyText, Ours, ParquetStage, Position, RaisedMetadataLimit, SheetMeasure,
    TextEncoding, TextUnit, ValueType,
};
unstable_use!(error::AddonCode);
unstable_use!(hangup::keep_ignored_hangup);
#[cfg(feature = "addons")]
pub use addon::{
    addons_unavailable, check_addon, check_addon_output, convert_with_addon, inspect_with_addon,
    remove_live_addon_folders, resolve_addon, AddonInspection, AddonJob, AddonProgram, AddonStore,
    AddonStoreError, AddonStream, EnabledAddon, KitCheck, KitResult, Provider,
};
pub use error::{DialectProblem, IqlebError, OutputDelimiterProblem, RejectedCell};
unstable_use!(fanout::{
    check_deck_fanout_bytes, check_fanout_bytes, check_fanout_layouts, check_fanout_size,
    fanout_bytes_message, pdf_selects_tables, planned_fanout_bytes, FanoutBytesRefusal, FanoutPart,
    FanoutRefusal, MAX_FANOUT_OUTPUTS, MAX_FANOUT_OUTPUT_BYTES,
});
pub use format::{
    allowed_outputs, default_output_path, route_maturity, routes, CodePage, Codec, ColumnType,
    Compression, CsvOptions, DelimitedOutputOptions, Family, FixedWidths, FixedWidthsError,
    InputEncoding, InputFormat, LineEnding, Maturity, MissingAddon, OutputFormat, Sheet, SheetKind,
    SheetSelector, UnsupportedCompressedInput, UnsupportedInputFormat, DEFAULT_ZSTD_LEVEL,
    MAX_ZSTD_LEVEL, MIN_ZSTD_LEVEL,
};
unstable_use!(format::{
    addon_format, addon_input, addon_route, AddonFormat, AddonRoute, AddonValidator,
    ADDON_FORMATS, ADDON_ROUTES,
    default_output_format, mirrored_output_dir, parse_delimiter, parse_output_delimiter,
    sheet_output_path,
    FamilyAvailability, UnsupportedInput, COMPOUND_INPUT_EXTENSIONS, COMPRESSION_EXTENSIONS,
    DECOMPRESSED_INPUT_EXTENSIONS, FAMILY_AVAILABILITY, INPUT_EXTENSIONS, MAX_FIXED_COLUMNS,
    MAX_FIXED_LINE_CHARS,
});
unstable_use!(image::{
    frame_count, icon_fit, image_frame_thumbnail, image_thumbnail, map_frames, IconFit,
    THUMBNAIL_MAX_SIDE,
});
unstable_use!(image_icon::convert_images_to_icon);
pub use image_pdf::{PdfOptionError, PdfOrientation, PdfPageOptions, PdfPageSize, SvgPdfRoute};
unstable_use!(image_pdf::{
    convert_images_to_pdf, plan_pdf_pages, PdfPagePlacement, PdfPagePlan, MAX_PDF_MARGIN_MM,
    MAX_PLANNED_PDF_PAGES,
});
pub use inspect::{
    inspect, inspect_collection, inspect_with, sheet_names, sheets, AudioInspection, AudioTag,
    CaptionCount, ColumnInfo, CuePreview, FrameRateInspection, ImageInspection, Inspection,
    ModelInspection, SubtitleInspection, VideoInspection, VideoStreamInspection,
};
unstable_use!(inspect::inspect_writer);
unstable_use!(inspect::{MAX_CUE_PREVIEW_CHARS, MAX_FIRST_CUES, MAX_TAG_VALUE_CHARS});
unstable_use!(inspect::{
    bounded_names, check_listed_selector, no_cell_sheets_error, no_tables_error,
    sheet_may_hold_data, workbook_part_reads,
});
unstable_use!(iqleb_image::counted);
unstable_use!(iqleb_image::FrameLayout);
pub use note::{NoteDetail, NoteKind};
unstable_use!(note::{split_notes, Note});
unstable_use!(output_check::{check_published, output_check, structural_output, OutputCheck});
unstable_use!(panic_scope::in_recovered_region);
pub use progress::Progress;
unstable_use!(read::csv::{
    check_dialect, delimiter_in_use, detected_encoding, encoding_choices, encoding_in_use,
    EncodingChoice,
});
unstable_use!(read::guard::human_bytes);
unstable_use!(read::sqlite::{share_sqlite, sqlite_is_shared, table_names_within, SharedSqlite});
#[cfg(all(debug_assertions, feature = "unstable-api"))]
#[doc(hidden)]
pub use shared_archive::archive_parses;
unstable_use!(shared_archive::{
    bound_sharing_by_open_files, share_archives, shared_input_cap, workbook_loads, SharedArchives,
});
unstable_use!(sniff::{
    offered_format, refine_format, refine_format_for, suggested_delimiter, txt_looks_non_tabular,
});
pub use stats::{ColumnStats, LeftOut, LeftOutReason, StatsGaps, StatsScope, StatsSource};
pub use types::UiType;
unstable_use!(verify::verify_output);
